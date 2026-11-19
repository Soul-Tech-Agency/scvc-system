use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const CALLS_PER_MINUTE: u32 = 60;
const MAX_KEYS: usize = 10_000;

const REJECTED_TTL: Duration = Duration::from_secs(60);
const DIRECTORY_TTL: Duration = Duration::from_secs(30);
const DIRECTORY_REFRESH: Duration = Duration::from_secs(2);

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

    /// Takes `count` permits for the member and the company, or none when
    /// fewer are left (a stock batch is one write of `count` movements).
    pub fn allow_n(&self, user_id: Uuid, company_id: Uuid, count: u32) -> bool {
        self.take_n(
            &[Key::Member(company_id, user_id), Key::Company(company_id)],
            Instant::now(),
            count,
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
        self.take_n(keys, now, 1)
    }

    fn take_n(&self, keys: &[Key], now: Instant, count: u32) -> bool {
        let mut windows = self.lock();
        if windows.len() >= MAX_KEYS {
            windows.retain(|_, (start, _)| now.duration_since(*start) < self.window);
        }
        let left = |key: &Key| match windows.get(key) {
            Some((start, used)) if now.duration_since(*start) < self.window => {
                self.limit.saturating_sub(*used)
            }
            _ => self.limit,
        };
        if keys.iter().any(|key| left(key) < count.max(1)) {
            return false;
        }
        for key in keys {
            let entry = windows.entry(*key).or_insert((now, 0));
            if now.duration_since(entry.0) >= self.window {
                *entry = (now, 0);
            }
            entry.1 += count;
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

#[derive(Default)]
pub struct Directory {
    lists: Mutex<HashMap<Uuid, (Instant, Vec<serde_json::Value>)>>,
}

impl Directory {
    fn lock(&self) -> MutexGuard<'_, HashMap<Uuid, (Instant, Vec<serde_json::Value>)>> {
        self.lists
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn get(&self, connection_id: Uuid) -> Option<Vec<serde_json::Value>> {
        self.get_at(connection_id, Instant::now())
    }

    fn get_at(&self, connection_id: Uuid, now: Instant) -> Option<Vec<serde_json::Value>> {
        self.lock()
            .get(&connection_id)
            .filter(|(since, _)| now.duration_since(*since) < DIRECTORY_TTL)
            .map(|(_, list)| list.clone())
    }

    pub fn recent(&self, connection_id: Uuid) -> Option<Vec<serde_json::Value>> {
        self.recent_at(connection_id, Instant::now())
    }

    fn recent_at(&self, connection_id: Uuid, now: Instant) -> Option<Vec<serde_json::Value>> {
        self.lock()
            .get(&connection_id)
            .filter(|(since, _)| now.duration_since(*since) < DIRECTORY_REFRESH)
            .map(|(_, list)| list.clone())
    }

    pub fn put(&self, connection_id: Uuid, list: Vec<serde_json::Value>) {
        self.put_at(connection_id, list, Instant::now());
    }

    fn put_at(&self, connection_id: Uuid, list: Vec<serde_json::Value>, now: Instant) {
        let mut lists = self.lock();
        if lists.len() >= MAX_KEYS {
            lists.retain(|_, (since, _)| now.duration_since(*since) < DIRECTORY_TTL);
        }
        if lists.len() < MAX_KEYS {
            lists.insert(connection_id, (now, list));
        }
    }

    pub fn forget(&self, connection_id: Uuid) {
        self.lock().remove(&connection_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_takes_all_its_permits_or_none() {
        let limiter = Limiter::new(5, Duration::from_secs(60));
        let (user, company) = (Uuid::now_v7(), Uuid::now_v7());

        assert!(limiter.allow_n(user, company, 3));
        assert!(!limiter.allow_n(user, company, 3));
        assert!(limiter.allow_n(user, company, 2));
        assert!(!limiter.allow(user, company));
    }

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

    #[test]
    fn a_cached_list_expires_after_the_ttl_and_can_be_forgotten() {
        let directory = Directory::default();
        let connection = Uuid::from_u128(1);
        let start = Instant::now();
        directory.put_at(connection, vec![serde_json::json!({})], start);
        assert!(
            directory
                .get_at(connection, start + Duration::from_secs(29))
                .is_some()
        );
        assert!(
            directory
                .get_at(connection, start + Duration::from_secs(30))
                .is_none()
        );
        assert!(
            directory
                .recent_at(connection, start + Duration::from_secs(1))
                .is_some()
        );
        assert!(
            directory
                .recent_at(connection, start + Duration::from_secs(2))
                .is_none()
        );
        directory.forget(connection);
        assert!(directory.get_at(connection, start).is_none());
    }
}
