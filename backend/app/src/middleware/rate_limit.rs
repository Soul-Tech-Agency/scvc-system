use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;

use super::client::ClientAddress;

const PRUNE_EVERY: u64 = 1024;

pub struct RateLimiter {
    limit: usize,
    window: Duration,
    state: Mutex<Hits>,
}

#[derive(Default)]
struct Hits {
    calls: u64,
    by_ip: HashMap<Option<IpAddr>, VecDeque<Instant>>,
}

impl RateLimiter {
    pub fn per_minute(limit: usize) -> Self {
        Self::new(limit, Duration::from_secs(60))
    }

    fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window,
            state: Mutex::new(Hits::default()),
        }
    }

    fn allow(&self, ip: Option<IpAddr>, now: Instant) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let window = self.window;
        let expired = |hit: &Instant| now.duration_since(*hit) >= window;

        state.calls += 1;
        if state.calls.is_multiple_of(PRUNE_EVERY) {
            state
                .by_ip
                .retain(|_, hits| hits.back().is_some_and(|hit| !expired(hit)));
        }

        let hits = state.by_ip.entry(ip.map(bucket)).or_default();
        while hits.front().is_some_and(expired) {
            hits.pop_front();
        }
        if hits.len() >= self.limit {
            return false;
        }
        hits.push_back(now);
        true
    }
}

fn bucket(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & !(u128::MAX >> 64))),
        v4 => v4,
    }
}

fn is_limited(method: &Method, path: &str) -> bool {
    path.starts_with("/auth/") || (method == Method::POST && path == "/users")
}

pub async fn limit(
    State(limiter): State<Arc<RateLimiter>>,
    request: Request,
    next: Next,
) -> Response {
    if is_limited(request.method(), request.uri().path()) {
        let ip = request
            .extensions()
            .get::<ClientAddress>()
            .and_then(|client| client.ip);
        if !limiter.allow(ip, Instant::now()) {
            return super::error_response(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                "Muitas tentativas. Aguarde um minuto.",
            );
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::routing::{get, post};
    use tower::ServiceExt;

    use super::*;

    fn ip(value: &str) -> Option<IpAddr> {
        Some(value.parse().unwrap())
    }

    #[test]
    fn allows_up_to_the_limit_in_the_window() {
        let limiter = RateLimiter::per_minute(20);
        let now = Instant::now();

        for _ in 0..20 {
            assert!(limiter.allow(ip("203.0.113.7"), now));
        }
        assert!(!limiter.allow(ip("203.0.113.7"), now));
    }

    #[test]
    fn counts_each_ip_separately() {
        let limiter = RateLimiter::per_minute(1);
        let now = Instant::now();

        assert!(limiter.allow(ip("203.0.113.7"), now));
        assert!(limiter.allow(ip("203.0.113.8"), now));
        assert!(!limiter.allow(ip("203.0.113.7"), now));
    }

    #[test]
    fn counts_ipv6_by_its_64_prefix() {
        let limiter = RateLimiter::per_minute(1);
        let now = Instant::now();

        assert!(limiter.allow(ip("2001:db8:1:2::1"), now));
        assert!(!limiter.allow(ip("2001:db8:1:2:ffff:ffff:ffff:ffff"), now));
        assert!(limiter.allow(ip("2001:db8:1:3::1"), now));
    }

    #[test]
    fn counts_ipv4_by_the_full_address() {
        let limiter = RateLimiter::per_minute(1);
        let now = Instant::now();

        assert!(limiter.allow(ip("203.0.113.7"), now));
        assert!(limiter.allow(ip("203.0.113.8"), now));
        assert!(!limiter.allow(ip("::ffff:203.0.113.7"), now));
    }

    #[test]
    fn allows_again_after_the_window() {
        let limiter = RateLimiter::per_minute(1);
        let now = Instant::now();

        assert!(limiter.allow(ip("203.0.113.7"), now));
        assert!(!limiter.allow(ip("203.0.113.7"), now + Duration::from_secs(59)));
        assert!(limiter.allow(ip("203.0.113.7"), now + Duration::from_secs(60)));
    }

    #[test]
    fn never_allows_more_than_the_limit_in_any_window() {
        let limiter = RateLimiter::per_minute(20);
        let start = Instant::now();
        let mut allowed = Vec::new();

        for second in 0..180 {
            let now = start + Duration::from_secs(second);
            if limiter.allow(ip("203.0.113.7"), now) {
                allowed.push(second);
            }
        }

        for (index, second) in allowed.iter().enumerate() {
            let in_window = allowed[index..]
                .iter()
                .take_while(|s| **s < second + 60)
                .count();
            assert!(in_window <= 20);
        }
    }

    fn app(limiter: Arc<RateLimiter>) -> Router {
        Router::new()
            .route("/auth/codes", post(|| async { "ok" }))
            .route("/users", post(|| async { "ok" }).get(|| async { "ok" }))
            .route("/partners", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(limiter, limit))
    }

    fn request(method: &str, uri: &str) -> Request {
        axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .unwrap()
    }

    #[tokio::test]
    async fn answers_429_on_auth_routes_above_the_limit() {
        let app = app(Arc::new(RateLimiter::per_minute(1)));

        let first = app
            .clone()
            .oneshot(request("POST", "/auth/codes"))
            .await
            .unwrap();
        let second = app.oneshot(request("POST", "/auth/codes")).await.unwrap();

        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(second.status(), StatusCode::TOO_MANY_REQUESTS);
        let body = axum::body::to_bytes(second.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "too_many_requests");
        assert_eq!(
            json["error"]["message"],
            "Muitas tentativas. Aguarde um minuto."
        );
    }

    #[tokio::test]
    async fn limits_sign_up() {
        let app = app(Arc::new(RateLimiter::per_minute(1)));

        app.clone()
            .oneshot(request("POST", "/users"))
            .await
            .unwrap();
        let second = app.oneshot(request("POST", "/users")).await.unwrap();

        assert_eq!(second.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn does_not_limit_other_routes() {
        let app = app(Arc::new(RateLimiter::per_minute(1)));

        for _ in 0..3 {
            assert_eq!(
                app.clone()
                    .oneshot(request("GET", "/partners"))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::OK
            );
            assert_eq!(
                app.clone()
                    .oneshot(request("GET", "/users"))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::OK
            );
        }
    }
}
