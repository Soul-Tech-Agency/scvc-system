use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;

use crate::config::ClientIpHeader;
use crate::middleware::client_ip::client_ip;

const LIMIT: usize = 20;
const WINDOW: Duration = Duration::from_secs(60);

pub struct RateLimiter {
    limit: usize,
    window: Duration,
    state: Mutex<Hits>,
}

struct Hits {
    by_ip: HashMap<IpAddr, VecDeque<Instant>>,
    last_prune: Instant,
}

impl RateLimiter {
    pub fn new(limit: usize, window: Duration, now: Instant) -> Self {
        Self {
            limit,
            window,
            state: Mutex::new(Hits {
                by_ip: HashMap::new(),
                last_prune: now,
            }),
        }
    }

    pub fn allow(&self, ip: IpAddr, now: Instant) -> bool {
        let mut hits = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let window = self.window;
        let is_recent = |hit: &Instant| now.saturating_duration_since(*hit) < window;

        if now.saturating_duration_since(hits.last_prune) >= window {
            hits.by_ip
                .retain(|_, times| times.back().is_some_and(is_recent));
            hits.last_prune = now;
        }

        let times = hits.by_ip.entry(ip).or_default();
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
    limiter: Arc<RateLimiter>,
    client_ip_header: ClientIpHeader,
}

impl RateLimit {
    pub fn new(client_ip_header: ClientIpHeader) -> Self {
        Self {
            limiter: Arc::new(RateLimiter::new(LIMIT, WINDOW, Instant::now())),
            client_ip_header,
        }
    }
}

fn is_limited(method: &Method, path: &str) -> bool {
    path == "/auth"
        || path.starts_with("/auth/")
        || (method == Method::POST
            && (path == "/users" || path == "/me/contact-changes" || is_company_purge(path)))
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

    let ip = client_ip(&request, rate_limit.client_ip_header)
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));

    if rate_limit.limiter.allow(ip, Instant::now()) {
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
        assert!(!hits.by_ip.contains_key(&ip("203.0.113.7")));
        assert!(hits.by_ip.contains_key(&ip("198.51.100.4")));
    }
}
