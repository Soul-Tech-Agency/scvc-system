use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;

use crate::config::ClientIpSource;
use crate::middleware::client_ip::client_ip;

const LIMIT: usize = 20;
const WINDOW: Duration = Duration::from_secs(60);
const IPV6_NETWORK_MASK: u128 = u128::MAX << 64;

pub struct RateLimiter<K> {
    limit: usize,
    window: Duration,
    state: Mutex<Hits<K>>,
}

struct Hits<K> {
    by_key: HashMap<K, VecDeque<Instant>>,
    last_prune: Instant,
}

impl<K: Eq + Hash> RateLimiter<K> {
    pub fn new(limit: usize, window: Duration, now: Instant) -> Self {
        Self {
            limit,
            window,
            state: Mutex::new(Hits {
                by_key: HashMap::new(),
                last_prune: now,
            }),
        }
    }

    pub fn allow(&self, key: K, now: Instant) -> bool {
        let mut hits = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let window = self.window;
        let is_recent = |hit: &Instant| now.saturating_duration_since(*hit) < window;

        if now.saturating_duration_since(hits.last_prune) >= window {
            hits.by_key
                .retain(|_, times| times.back().is_some_and(is_recent));
            hits.last_prune = now;
        }

        let times = hits.by_key.entry(key).or_default();
        while times.front().is_some_and(|hit| !is_recent(hit)) {
            times.pop_front();
        }

        if times.len() >= self.limit {
            return false;
        }

        times.push_back(now);
        true
    }
}

#[derive(Clone)]
pub struct RateLimit {
    limiter: Arc<RateLimiter<IpAddr>>,
    client_ip: ClientIpSource,
}

impl RateLimit {
    pub fn new(client_ip: ClientIpSource) -> Self {
        Self {
            limiter: Arc::new(RateLimiter::new(LIMIT, WINDOW, Instant::now())),
            client_ip,
        }
    }
}

fn is_limited(method: &Method, path: &str) -> bool {
    path == "/auth"
        || path.starts_with("/auth/")
        || (method == Method::POST
            && (path == "/users"
                || path == "/me/contact-changes"
                || path == "/members"
                || is_company_purge(path)))
}

fn client_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6(Ipv6Addr::from(u128::from(address) & IPV6_NETWORK_MASK)),
        address => address,
    }
}

fn is_company_purge(path: &str) -> bool {
    path == "/company/purge"
        || path
            .strip_prefix("/companies/")
            .and_then(|rest| rest.strip_suffix("/purge"))
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}

pub async fn limit(State(rate_limit): State<RateLimit>, request: Request, next: Next) -> Response {
    if !is_limited(request.method(), request.uri().path()) {
        return next.run(request).await;
    }

    let ip = client_ip(&request, rate_limit.client_ip).unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));

    if rate_limit.limiter.allow(client_key(ip), Instant::now()) {
        next.run(request).await
    } else {
        error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_requests",
            "Muitas tentativas. Aguarde um minuto.",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(value: &str) -> IpAddr {
        value.parse().unwrap()
    }

    #[test]
    fn allows_up_to_the_limit_in_the_window() {
        let start = Instant::now();
        let limiter = RateLimiter::new(3, WINDOW, start);

        assert!(limiter.allow(ip("203.0.113.7"), start));
        assert!(limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(1)));
        assert!(limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(2)));
        assert!(!limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(3)));
    }

    #[test]
    fn counts_each_ip_on_its_own() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW, start);

        assert!(limiter.allow(ip("203.0.113.7"), start));
        assert!(limiter.allow(ip("198.51.100.4"), start));
        assert!(!limiter.allow(ip("203.0.113.7"), start));
    }

    #[test]
    fn allows_again_when_the_oldest_request_leaves_the_window() {
        let start = Instant::now();
        let limiter = RateLimiter::new(2, WINDOW, start);
        limiter.allow(ip("203.0.113.7"), start);
        limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(30));

        assert!(!limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(59)));
        assert!(limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(60)));
        assert!(!limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(61)));
    }

    #[test]
    fn rejected_requests_do_not_count() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW, start);
        limiter.allow(ip("203.0.113.7"), start);

        for second in 1..60 {
            limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(second));
        }

        assert!(limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(60)));
    }

    #[test]
    fn the_routes_that_send_a_code_share_the_budget_and_the_others_do_not() {
        for (method, path) in [
            (Method::POST, "/auth/codes"),
            (Method::POST, "/auth/contact-changes"),
            (Method::GET, "/auth/sessions"),
            (Method::POST, "/auth"),
            (Method::POST, "/users"),
            (Method::POST, "/me/contact-changes"),
            (Method::POST, "/members"),
            (Method::POST, "/company/purge"),
            (
                Method::POST,
                "/companies/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/purge",
            ),
        ] {
            assert!(is_limited(&method, path), "{method} {path}");
        }
        for (method, path) in [
            (Method::GET, "/users"),
            (Method::GET, "/me"),
            (Method::PATCH, "/me"),
            (Method::GET, "/me/contact-changes"),
            (Method::GET, "/members"),
            (
                Method::PATCH,
                "/members/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5",
            ),
            (Method::POST, "/me/purge"),
            (Method::GET, "/authors"),
            (Method::GET, "/partners"),
            (Method::POST, "/company/purge/cancel"),
            (
                Method::POST,
                "/companies/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/purge/cancel",
            ),
            (Method::GET, "/company/purge"),
            (Method::POST, "/companies//purge"),
            (Method::POST, "/companies/purge"),
            (
                Method::POST,
                "/partners/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/purge",
            ),
            (
                Method::POST,
                "/members/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/purge",
            ),
        ] {
            assert!(!is_limited(&method, path), "{method} {path}");
        }
    }

    #[test]
    fn forgets_ips_that_went_quiet() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW, start);
        limiter.allow(ip("203.0.113.7"), start);

        limiter.allow(ip("198.51.100.4"), start + Duration::from_secs(61));

        let hits = limiter.state.lock().unwrap();
        assert!(!hits.by_key.contains_key(&ip("203.0.113.7")));
        assert!(hits.by_key.contains_key(&ip("198.51.100.4")));
    }

    #[test]
    fn an_ipv6_client_is_counted_by_its_64_network() {
        assert_eq!(
            client_key(ip("2001:db8:aa:bb:1:2:3:4")),
            ip("2001:db8:aa:bb::")
        );
        assert_eq!(
            client_key(ip("2001:db8:aa:bb:ffff:ffff:ffff:ffff")),
            client_key(ip("2001:db8:aa:bb::1"))
        );
        assert_ne!(
            client_key(ip("2001:db8:aa:bb::1")),
            client_key(ip("2001:db8:aa:bc::1"))
        );
    }

    #[test]
    fn an_ipv4_client_is_counted_by_its_full_address() {
        assert_eq!(client_key(ip("203.0.113.7")), ip("203.0.113.7"));
        assert_ne!(client_key(ip("203.0.113.7")), client_key(ip("203.0.113.8")));
    }

    #[test]
    fn an_ipv4_mapped_ipv6_client_is_counted_as_its_ipv4_address() {
        assert_eq!(client_key(ip("::ffff:203.0.113.7")), ip("203.0.113.7"));
        assert_ne!(
            client_key(ip("::ffff:203.0.113.7")),
            client_key(ip("::ffff:203.0.113.8"))
        );
    }

    #[test]
    fn every_address_of_an_ipv6_network_shares_the_budget() {
        let start = Instant::now();
        let limiter = RateLimiter::new(2, WINDOW, start);

        assert!(limiter.allow(client_key(ip("2001:db8:aa:bb::1")), start));
        assert!(limiter.allow(client_key(ip("2001:db8:aa:bb::2")), start));
        assert!(!limiter.allow(client_key(ip("2001:db8:aa:bb::3")), start));
        assert!(limiter.allow(client_key(ip("2001:db8:aa:bc::1")), start));
    }

    #[test]
    fn a_key_that_keeps_trying_never_holds_more_hits_than_the_limit() {
        let start = Instant::now();
        let limiter = RateLimiter::new(3, WINDOW, start);

        for millisecond in 0..5_000 {
            limiter.allow(
                ip("203.0.113.7"),
                start + Duration::from_millis(millisecond),
            );
        }

        let hits = limiter.state.lock().unwrap();
        assert_eq!(hits.by_key[&ip("203.0.113.7")].len(), 3);
    }

    #[test]
    fn a_flood_of_distinct_addresses_is_forgotten_by_the_first_call_after_the_window() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW, start);
        for host in 0..10_000u32 {
            limiter.allow(IpAddr::from(host.to_be_bytes()), start);
        }
        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 10_000);

        limiter.allow(ip("198.51.100.4"), start + WINDOW);

        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 1);
    }

    #[test]
    fn a_key_still_inside_its_window_survives_the_cleanup() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW, start);
        limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(30));

        let other = limiter.allow(ip("198.51.100.4"), start + Duration::from_secs(61));
        let kept = limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(61));

        assert!(other);
        assert!(!kept);
    }

    #[test]
    fn every_address_of_one_ipv6_network_takes_one_entry() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW, start);

        for host in 0..10_000u128 {
            let address = Ipv6Addr::from((0x2001_0db8_00aa_00bb_u128 << 64) | host);
            limiter.allow(client_key(IpAddr::V6(address)), start);
        }

        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 1);
    }

    #[test]
    fn an_ipv4_mapped_address_and_the_ipv4_address_share_the_entry() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW, start);

        assert!(limiter.allow(client_key(ip("203.0.113.7")), start));
        assert!(!limiter.allow(client_key(ip("::ffff:203.0.113.7")), start));
    }
}
