use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const CALLS_PER_MINUTE: u32 = 60;
const MAX_KEYS: usize = 10_000;

const REJECTED_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Member(Uuid, Uuid),
    Company(Uuid),
    Everywhere(Uuid),
    Address(IpAddr),
}

pub struct Limiter {
    limit: u32,
    window: Duration,
    windows: Mutex<HashMap<Key, (Instant, u32)>>,
}

impl Limiter {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            windows: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, user_id: Uuid, company_id: Uuid) -> bool {
        self.allow_at(user_id, company_id, Instant::now())
    }

    fn allow_at(&self, user_id: Uuid, company_id: Uuid, now: Instant) -> bool {
        self.take(
            &[Key::Member(company_id, user_id), Key::Company(company_id)],
            now,
        )
    }

    pub fn allow_member(&self, user_id: Uuid) -> bool {
        self.take(&[Key::Everywhere(user_id)], Instant::now())
    }

    pub fn address_blocked(&self, address: IpAddr) -> bool {
        self.is_full(&self.lock(), &[Key::Address(address)], Instant::now())
    }

    pub fn address_failed(&self, address: IpAddr) {
        self.take(&[Key::Address(address)], Instant::now());
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Key, (Instant, u32)>> {
        self.windows
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn is_full(&self, windows: &HashMap<Key, (Instant, u32)>, keys: &[Key], now: Instant) -> bool {
        keys.iter().any(|key| {
            windows.get(key).is_some_and(|(start, count)| {
                now.duration_since(*start) < self.window && *count >= self.limit
            })
        })
    }

    fn take(&self, keys: &[Key], now: Instant) -> bool {
        let mut windows = self.lock();
        if windows.len() >= MAX_KEYS {
            windows.retain(|_, (start, _)| now.duration_since(*start) < self.window);
        }
        if self.is_full(&windows, keys, now) {
            return false;
        }
        for key in keys {
            let entry = windows.entry(*key).or_insert((now, 0));
            if now.duration_since(entry.0) >= self.window {
                *entry = (now, 0);
            }
            entry.1 += 1;
        }
        true
    }
}

#[derive(Default)]
pub struct Rejected {
    tokens: Mutex<HashMap<Vec<u8>, Instant>>,
}

impl Rejected {
    fn digest(token: &str) -> Vec<u8> {
        Sha256::digest(token.as_bytes()).to_vec()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Vec<u8>, Instant>> {
        self.tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn contains(&self, token: &str) -> bool {
        self.contains_at(token, Instant::now())
    }

    fn contains_at(&self, token: &str, now: Instant) -> bool {
        self.lock()
            .get(&Self::digest(token))
            .is_some_and(|since| now.duration_since(*since) < REJECTED_TTL)
    }

    pub fn insert(&self, token: &str) {
        self.insert_at(token, Instant::now());
    }

    fn insert_at(&self, token: &str, now: Instant) {
        let mut tokens = self.lock();
        if tokens.len() >= MAX_KEYS {
            tokens.retain(|_, since| now.duration_since(*since) < REJECTED_TTL);
        }
        if tokens.len() < MAX_KEYS {
            tokens.insert(Self::digest(token), now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_a_member_above_the_limit_until_the_window_passes() {
        let limiter = Limiter::new(2, Duration::from_secs(60));
        let (user, company, now) = (Uuid::now_v7(), Uuid::now_v7(), Instant::now());
        assert!(limiter.allow_at(user, company, now));
        assert!(limiter.allow_at(user, company, now));
        assert!(!limiter.allow_at(user, company, now));
        assert!(limiter.allow_at(user, company, now + Duration::from_secs(60)));
    }

    #[test]
    fn the_member_bucket_is_apart_from_every_company_budget() {
        let limiter = Limiter::new(1, Duration::from_secs(60));
        let (user, company) = (Uuid::now_v7(), Uuid::now_v7());
        assert!(limiter.allow_member(user));
        assert!(!limiter.allow_member(user));
        assert!(limiter.allow(user, company));
    }

    #[test]
    fn the_company_budget_stops_every_member() {
        let limiter = Limiter::new(2, Duration::from_secs(60));
        let (company, now) = (Uuid::now_v7(), Instant::now());
        assert!(limiter.allow_at(Uuid::now_v7(), company, now));
        assert!(limiter.allow_at(Uuid::now_v7(), company, now));
        assert!(!limiter.allow_at(Uuid::now_v7(), company, now));
        assert!(limiter.allow_at(Uuid::now_v7(), Uuid::now_v7(), now));
    }

    #[test]
    fn an_address_with_failed_attempts_is_blocked_apart_from_members() {
        let limiter = Limiter::new(2, Duration::from_secs(60));
        let (address, other) = (IpAddr::from([10, 0, 0, 1]), IpAddr::from([10, 0, 0, 2]));
        limiter.address_failed(address);
        assert!(!limiter.address_blocked(address));
        limiter.address_failed(address);
        assert!(limiter.address_blocked(address));
        assert!(!limiter.address_blocked(other));
        assert!(limiter.allow(Uuid::now_v7(), Uuid::now_v7()));
    }

    #[test]
    fn a_member_counts_per_company() {
        let limiter = Limiter::new(1, Duration::from_secs(60));
        let (user, now) = (Uuid::now_v7(), Instant::now());
        assert!(limiter.allow_at(user, Uuid::now_v7(), now));
        assert!(limiter.allow_at(user, Uuid::now_v7(), now));
    }

    #[test]
    fn a_rejected_token_is_remembered_for_a_minute_and_the_cache_is_capped() {
        let rejected = Rejected::default();
        let now = Instant::now();
        rejected.insert_at("sca_bad", now);
        assert!(rejected.contains_at("sca_bad", now + Duration::from_secs(59)));
        assert!(!rejected.contains_at("sca_bad", now + Duration::from_secs(60)));
        assert!(!rejected.contains_at("sca_other", now));
        for n in 0..MAX_KEYS + 5 {
            rejected.insert_at(&format!("sca_{n}"), now);
        }
        assert_eq!(rejected.lock().len(), MAX_KEYS);
    }
}
