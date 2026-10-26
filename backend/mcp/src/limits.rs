use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use uuid::Uuid;

pub const CALLS_PER_MINUTE: u32 = 60;
const MAX_KEYS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Member(Uuid, Uuid),
    Company(Uuid),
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
        let mut windows = self
            .windows
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if windows.len() >= MAX_KEYS {
            windows.retain(|_, (start, _)| now.duration_since(*start) < self.window);
        }
        let keys = [Key::Member(company_id, user_id), Key::Company(company_id)];
        let full = keys.iter().any(|key| {
            windows.get(key).is_some_and(|(start, count)| {
                now.duration_since(*start) < self.window && *count >= self.limit
            })
        });
        if full {
            return false;
        }
        for key in keys {
            let entry = windows.entry(key).or_insert((now, 0));
            if now.duration_since(entry.0) >= self.window {
                *entry = (now, 0);
            }
            entry.1 += 1;
        }
        true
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
    fn the_company_budget_stops_every_member() {
        let limiter = Limiter::new(2, Duration::from_secs(60));
        let (company, now) = (Uuid::now_v7(), Instant::now());
        assert!(limiter.allow_at(Uuid::now_v7(), company, now));
        assert!(limiter.allow_at(Uuid::now_v7(), company, now));
        assert!(!limiter.allow_at(Uuid::now_v7(), company, now));
        assert!(limiter.allow_at(Uuid::now_v7(), Uuid::now_v7(), now));
    }

    #[test]
    fn a_member_counts_per_company() {
        let limiter = Limiter::new(1, Duration::from_secs(60));
        let (user, now) = (Uuid::now_v7(), Instant::now());
        assert!(limiter.allow_at(user, Uuid::now_v7(), now));
        assert!(limiter.allow_at(user, Uuid::now_v7(), now));
    }
}
