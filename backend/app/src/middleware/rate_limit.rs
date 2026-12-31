use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use sha2::{Digest, Sha256};
use shared_kernel::http::error_response;
use subtle::ConstantTimeEq;

use crate::config::Environment;
use crate::middleware::client_ip;

const LIMIT: usize = 20;
const WINDOW: Duration = Duration::from_secs(60);
const IPV6_NETWORK_MASK: u128 = u128::MAX << 64;
const MAX_KEYS: usize = 100_000;
const PRUNE_BACKOFF: Duration = Duration::from_secs(1);
const INTROSPECT_LIMIT: usize = 600;
const INTROSPECT_GLOBAL_LIMIT: usize = 6000;
const AUTHORIZE_LIMIT: usize = 30;
const TOKEN_LIMIT: usize = 120;
const SIGN_UP_LIMIT: usize = 30;
const SIGN_UP_WINDOW: Duration = Duration::from_secs(60 * 60);
const ASSISTANT_TOKEN_PREFIX: &str = "sca_";
const MCP_SECRET_HEADER: &str = "x-mcp-secret";

pub struct RateLimiter<K> {
    limit: usize,
    window: Duration,
    max_keys: usize,
    state: Mutex<Hits<K>>,
}

struct Hits<K> {
    by_key: HashMap<K, VecDeque<Instant>>,
    fruitless_prune_at: Option<Instant>,
}

impl<K> Hits<K> {
    fn prune(&mut self, now: Instant, window: Duration) {
        self.by_key.retain(|_, times| {
            times
                .back()
                .is_some_and(|hit| now.saturating_duration_since(*hit) < window)
        });
    }
}

impl<K: Eq + Hash> RateLimiter<K> {
    pub fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window,
            max_keys: MAX_KEYS,
            state: Mutex::new(Hits {
                by_key: HashMap::new(),
                fruitless_prune_at: None,
            }),
        }
    }

    #[cfg(test)]
    fn with_max_keys(self, max_keys: usize) -> Self {
        Self { max_keys, ..self }
    }

    pub fn prune(&self, now: Instant) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .prune(now, self.window);
    }

    pub fn allow(&self, key: K, now: Instant) -> bool {
        let mut hits = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let window = self.window;
        let is_recent = |hit: &Instant| now.saturating_duration_since(*hit) < window;

        if hits.by_key.len() >= self.max_keys && !hits.by_key.contains_key(&key) {
            let backing_off = hits
                .fruitless_prune_at
                .is_some_and(|at| now.saturating_duration_since(at) < PRUNE_BACKOFF);
            if !backing_off {
                hits.prune(now, window);
                hits.fruitless_prune_at = (hits.by_key.len() >= self.max_keys).then_some(now);
            }
            if hits.by_key.len() >= self.max_keys {
                return false;
            }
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

    /// Whether `allow` would take one more hit now, without counting it.
    pub fn has_room(&self, key: &K, now: Instant) -> bool {
        let hits = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        hits.by_key.get(key).is_none_or(|times| {
            let recent = times
                .iter()
                .filter(|hit| now.saturating_duration_since(**hit) < self.window);
            recent.count() < self.limit
        })
    }

    pub fn refund(&self, key: &K, at: Instant) {
        let mut hits = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(times) = hits.by_key.get_mut(key)
            && let Some(index) = times.iter().rposition(|hit| *hit == at)
        {
            times.remove(index);
        }
    }
}

impl<K: Eq + Hash + Send + 'static> RateLimiter<K> {
    pub fn shared(limit: usize, window: Duration) -> Arc<Self> {
        let limiter = Arc::new(Self::new(limit, window));
        prune_in_background(Arc::downgrade(&limiter), window);
        limiter
    }
}

fn prune_in_background<K: Eq + Hash + Send + 'static>(
    limiter: Weak<RateLimiter<K>>,
    every: Duration,
) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    runtime.spawn(async move {
        let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
        loop {
            ticks.tick().await;
            let Some(limiter) = limiter.upgrade() else {
                break;
            };
            limiter.prune(Instant::now());
        }
    });
}

#[derive(Clone)]
pub struct RateLimit {
    limiter: Arc<RateLimiter<IpAddr>>,
    introspect: Arc<RateLimiter<IpAddr>>,
    introspect_global: Arc<RateLimiter<()>>,
    authorize: Arc<RateLimiter<IpAddr>>,
    token: Arc<RateLimiter<IpAddr>>,
    sign_ups: Arc<RateLimiter<IpAddr>>,
    introspection_secret_hash: Option<[u8; 32]>,
    environment: Environment,
}

impl RateLimit {
    pub fn new(introspection_secret: Option<&str>, environment: Environment) -> Self {
        Self {
            introspection_secret_hash: introspection_secret
                .map(|secret| Sha256::digest(secret.as_bytes()).into()),
            limiter: RateLimiter::shared(LIMIT, WINDOW),
            introspect: RateLimiter::shared(INTROSPECT_LIMIT, WINDOW),
            introspect_global: RateLimiter::shared(INTROSPECT_GLOBAL_LIMIT, WINDOW),
            authorize: RateLimiter::shared(AUTHORIZE_LIMIT, WINDOW),
            token: RateLimiter::shared(TOKEN_LIMIT, WINDOW),
            sign_ups: RateLimiter::shared(SIGN_UP_LIMIT, SIGN_UP_WINDOW),
            environment,
        }
    }
}

impl RateLimit {
    fn is_secret(&self, secret: &str) -> bool {
        let Some(expected) = &self.introspection_secret_hash else {
            return false;
        };
        let hash: [u8; 32] = Sha256::digest(secret.as_bytes()).into();
        bool::from(hash.ct_eq(expected))
    }

    fn is_mcp(&self, headers: &HeaderMap) -> bool {
        bearer(headers).is_some_and(|secret| self.is_secret(secret))
    }

    fn is_assistant(&self, headers: &HeaderMap) -> bool {
        bearer(headers).is_some_and(|token| token.starts_with(ASSISTANT_TOKEN_PREFIX))
            && headers
                .get(MCP_SECRET_HEADER)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|secret| self.is_secret(secret))
    }
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim())
}

fn is_sign_up(method: &Method, path: &str) -> bool {
    method == Method::POST && path == "/users"
}

fn is_member_addition(method: &Method, path: &str) -> bool {
    method == Method::POST && path == "/members"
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
    let (method, path) = (request.method(), request.uri().path());
    let ip = client_key(client_ip::of(&request).unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
    let now = Instant::now();

    if method == Method::POST && path == "/oauth/introspect" {
        return if rate_limit.is_mcp(request.headers())
            || rate_limit.introspect.allow(ip, now) && rate_limit.introspect_global.allow((), now)
        {
            next.run(request).await
        } else {
            error_response(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                crate::middleware::assistant_rate_limit::TOO_MANY,
            )
        };
    }
    let limiter = if method == Method::GET && path == "/oauth/authorize" {
        &rate_limit.authorize
    } else if method == Method::POST && matches!(path, "/oauth/token" | "/oauth/revoke") {
        &rate_limit.token
    } else if is_member_addition(method, path) && rate_limit.is_assistant(request.headers()) {
        return next.run(request).await;
    } else if is_limited(method, path) {
        &rate_limit.limiter
    } else {
        return next.run(request).await;
    };

    if !limiter.allow(ip, now) {
        return error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_requests",
            "Muitas tentativas. Aguarde um minuto.",
        );
    }
    if !is_sign_up(method, path) || rate_limit.environment == Environment::Development {
        return next.run(request).await;
    }
    if !rate_limit.sign_ups.allow(ip, now) {
        return error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_requests",
            "Muitas contas foram criadas nesta internet na última hora. Tente de novo mais tarde.",
        );
    }
    let response = next.run(request).await;
    if response.status() != StatusCode::CREATED {
        rate_limit.sign_ups.refund(&ip, now);
    }
    response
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
        let limiter = RateLimiter::new(3, WINDOW);

        assert!(limiter.allow(ip("203.0.113.7"), start));
        assert!(limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(1)));
        assert!(limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(2)));
        assert!(!limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(3)));
    }

    #[test]
    fn counts_each_ip_on_its_own() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW);

        assert!(limiter.allow(ip("203.0.113.7"), start));
        assert!(limiter.allow(ip("198.51.100.4"), start));
        assert!(!limiter.allow(ip("203.0.113.7"), start));
    }

    #[test]
    fn allows_again_when_the_oldest_request_leaves_the_window() {
        let start = Instant::now();
        let limiter = RateLimiter::new(2, WINDOW);
        limiter.allow(ip("203.0.113.7"), start);
        limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(30));

        assert!(!limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(59)));
        assert!(limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(60)));
        assert!(!limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(61)));
    }

    #[test]
    fn rejected_requests_do_not_count() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW);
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
        let limiter = RateLimiter::new(1, WINDOW);
        limiter.allow(ip("203.0.113.7"), start);
        limiter.allow(ip("198.51.100.4"), start + Duration::from_secs(30));

        limiter.prune(start + Duration::from_secs(61));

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
        let limiter = RateLimiter::new(2, WINDOW);

        assert!(limiter.allow(client_key(ip("2001:db8:aa:bb::1")), start));
        assert!(limiter.allow(client_key(ip("2001:db8:aa:bb::2")), start));
        assert!(!limiter.allow(client_key(ip("2001:db8:aa:bb::3")), start));
        assert!(limiter.allow(client_key(ip("2001:db8:aa:bc::1")), start));
    }

    #[test]
    fn a_key_that_keeps_trying_never_holds_more_hits_than_the_limit() {
        let start = Instant::now();
        let limiter = RateLimiter::new(3, WINDOW);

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
    fn a_flood_of_distinct_addresses_is_forgotten_by_the_first_prune_after_the_window() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW);
        for host in 0..10_000u32 {
            limiter.allow(IpAddr::from(host.to_be_bytes()), start);
        }
        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 10_000);

        limiter.prune(start + WINDOW);
        limiter.allow(ip("198.51.100.4"), start + WINDOW);

        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 1);
    }

    #[test]
    fn a_key_still_inside_its_window_survives_the_cleanup() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW);
        limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(30));

        limiter.prune(start + Duration::from_secs(61));
        let kept = limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(61));
        let freed = limiter.allow(ip("203.0.113.7"), start + Duration::from_secs(91));

        assert!(!kept);
        assert!(freed);
    }

    #[test]
    fn every_address_of_one_ipv6_network_takes_one_entry() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW);

        for host in 0..10_000u128 {
            let address = Ipv6Addr::from((0x2001_0db8_00aa_00bb_u128 << 64) | host);
            limiter.allow(client_key(IpAddr::V6(address)), start);
        }

        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 1);
    }

    #[test]
    fn an_ipv4_mapped_address_and_the_ipv4_address_share_the_entry() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW);

        assert!(limiter.allow(client_key(ip("203.0.113.7")), start));
        assert!(!limiter.allow(client_key(ip("::ffff:203.0.113.7")), start));
    }

    #[test]
    fn a_full_map_refuses_new_keys_while_every_key_is_still_in_its_window() {
        let start = Instant::now();
        let limiter = RateLimiter::new(5, WINDOW).with_max_keys(3);
        for host in 1..=3u8 {
            assert!(limiter.allow(IpAddr::from([203, 0, 113, host]), start));
        }

        let newcomer = limiter.allow(ip("198.51.100.4"), start + Duration::from_secs(1));
        let known = limiter.allow(ip("203.0.113.1"), start + Duration::from_secs(1));

        assert!(!newcomer);
        assert!(known);
        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 3);
    }

    #[test]
    fn a_full_map_prunes_the_quiet_keys_to_make_room() {
        let start = Instant::now();
        let limiter = RateLimiter::new(5, WINDOW).with_max_keys(3);
        limiter.allow(ip("203.0.113.1"), start);
        limiter.allow(ip("203.0.113.2"), start);
        limiter.allow(ip("203.0.113.3"), start + Duration::from_secs(30));

        let newcomer = limiter.allow(ip("198.51.100.4"), start + Duration::from_secs(61));

        assert!(newcomer);
        let hits = limiter.state.lock().unwrap();
        assert_eq!(hits.by_key.len(), 2);
        assert!(hits.by_key.contains_key(&ip("203.0.113.3")));
    }

    #[test]
    fn the_map_holds_at_most_one_hundred_thousand_keys() {
        let start = Instant::now();
        let limiter = RateLimiter::new(1, WINDOW);
        for host in 0..100_001u32 {
            limiter.allow(IpAddr::from(host.to_be_bytes()), start);
        }

        assert_eq!(limiter.state.lock().unwrap().by_key.len(), 100_000);
    }

    #[tokio::test]
    async fn a_shared_limiter_prunes_in_the_background_without_a_request() {
        let limiter: Arc<RateLimiter<IpAddr>> = RateLimiter::shared(1, Duration::from_millis(50));
        limiter.allow(ip("203.0.113.7"), Instant::now());
        let deadline = Instant::now() + Duration::from_secs(30);

        while !limiter.state.lock().unwrap().by_key.is_empty() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        assert!(limiter.state.lock().unwrap().by_key.is_empty());
    }

    mod at_the_cap {
        use axum::Router;
        use axum::body::{Body, to_bytes};
        use axum::routing::post;
        use serde_json::{Value, json};
        use tower::ServiceExt;

        use super::*;

        fn router(max_keys: usize) -> Router {
            let rate_limit = RateLimit {
                limiter: Arc::new(RateLimiter::new(LIMIT, WINDOW).with_max_keys(max_keys)),
                ..RateLimit::new(None, Environment::Production)
            };
            Router::new()
                .route("/auth/codes", post(|| async { "ok" }))
                .route("/partners", post(|| async { "ok" }))
                .layer(axum::middleware::from_fn_with_state(rate_limit, limit))
        }

        async fn call(router: &Router, path: &str, from: &str) -> Response {
            let mut request = Request::post(path).body(Body::empty()).unwrap();
            request
                .extensions_mut()
                .insert(client_ip::ClientIp(Some(ip(from))));
            router.clone().oneshot(request).await.unwrap()
        }

        #[tokio::test]
        async fn a_new_ip_gets_429_when_the_map_is_full_and_a_known_ip_keeps_its_budget() {
            let router = router(2);
            assert_eq!(
                call(&router, "/auth/codes", "203.0.113.1").await.status(),
                StatusCode::OK
            );
            assert_eq!(
                call(&router, "/auth/codes", "203.0.113.2").await.status(),
                StatusCode::OK
            );

            let newcomer = call(&router, "/auth/codes", "203.0.113.3").await;
            let known = call(&router, "/auth/codes", "203.0.113.1").await;

            assert_eq!(newcomer.status(), StatusCode::TOO_MANY_REQUESTS);
            let bytes = to_bytes(newcomer.into_body(), usize::MAX).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({ "error": {
                    "code": "too_many_requests",
                    "message": "Muitas tentativas. Aguarde um minuto."
                } })
            );
            assert_eq!(known.status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn a_known_ip_still_stops_at_twenty_when_the_map_is_full() {
            let router = router(2);
            call(&router, "/auth/codes", "203.0.113.2").await;
            for _ in 0..LIMIT {
                assert_eq!(
                    call(&router, "/auth/codes", "203.0.113.1").await.status(),
                    StatusCode::OK
                );
            }

            let over = call(&router, "/auth/codes", "203.0.113.1").await;

            assert_eq!(over.status(), StatusCode::TOO_MANY_REQUESTS);
        }

        #[tokio::test]
        async fn a_full_map_never_stops_the_routes_that_are_not_limited() {
            let router = router(1);
            call(&router, "/auth/codes", "203.0.113.1").await;

            for host in 2..40 {
                let from = format!("203.0.113.{host}");
                assert_eq!(
                    call(&router, "/partners", &from).await.status(),
                    StatusCode::OK
                );
            }
        }

        #[tokio::test]
        async fn the_addresses_of_one_ipv6_network_take_one_place_in_a_full_map() {
            let router = router(1);
            assert_eq!(
                call(&router, "/auth/codes", "2001:db8:1:2::1")
                    .await
                    .status(),
                StatusCode::OK
            );

            let same_network = call(&router, "/auth/codes", "2001:db8:1:2:ffff::9").await;
            let other_network = call(&router, "/auth/codes", "2001:db8:1:3::1").await;

            assert_eq!(same_network.status(), StatusCode::OK);
            assert_eq!(other_network.status(), StatusCode::TOO_MANY_REQUESTS);
        }

        fn sign_ups(environment: Environment, answer: StatusCode) -> (RateLimit, Router) {
            let rate_limit = RateLimit {
                limiter: Arc::new(RateLimiter::new(1_000, WINDOW)),
                ..RateLimit::new(None, environment)
            };
            (rate_limit.clone(), sign_ups_under(rate_limit, answer))
        }

        fn sign_ups_under(rate_limit: RateLimit, answer: StatusCode) -> Router {
            Router::new()
                .route("/users", post(move || async move { answer }))
                .route("/auth/codes", post(|| async { "ok" }))
                .layer(axum::middleware::from_fn_with_state(rate_limit, limit))
        }

        #[tokio::test]
        async fn an_address_creates_at_most_30_accounts_an_hour() {
            let (_, router) = sign_ups(Environment::Production, StatusCode::CREATED);
            for _ in 0..30 {
                assert_eq!(
                    call(&router, "/users", "203.0.113.1").await.status(),
                    StatusCode::CREATED
                );
            }

            let over = call(&router, "/users", "203.0.113.1").await;
            let another = call(&router, "/users", "203.0.113.2").await;
            let code = call(&router, "/auth/codes", "203.0.113.1").await;

            assert_eq!(over.status(), StatusCode::TOO_MANY_REQUESTS);
            let bytes = to_bytes(over.into_body(), usize::MAX).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({ "error": {
                    "code": "too_many_requests",
                    "message": "Muitas contas foram criadas nesta internet na última hora. Tente de novo mais tarde."
                } })
            );
            assert_eq!(another.status(), StatusCode::CREATED);
            assert_eq!(code.status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn the_30_accounts_hold_every_address_and_are_left_out_only_in_development() {
            for (environment, after_the_30th) in [
                (Environment::Production, StatusCode::TOO_MANY_REQUESTS),
                (Environment::Development, StatusCode::CREATED),
            ] {
                let (_, router) = sign_ups(environment, StatusCode::CREATED);
                for _ in 0..30 {
                    call(&router, "/users", "127.0.0.1").await;
                }

                let over = call(&router, "/users", "127.0.0.1").await;

                assert_eq!(over.status(), after_the_30th, "{environment:?}");
            }
        }

        #[tokio::test]
        async fn a_refused_sign_up_does_not_count_toward_the_30_accounts() {
            let (rate_limit, refusing) = sign_ups(Environment::Production, StatusCode::CONFLICT);
            let router = sign_ups_under(rate_limit, StatusCode::CREATED);
            for _ in 0..40 {
                call(&refusing, "/users", "203.0.113.1").await;
            }

            for _ in 0..30 {
                assert_eq!(
                    call(&router, "/users", "203.0.113.1").await.status(),
                    StatusCode::CREATED
                );
            }
        }
    }

    #[test]
    fn after_a_prune_that_frees_nothing_a_full_map_waits_a_second_before_pruning_again() {
        let start = Instant::now();
        let limiter = RateLimiter::new(5, WINDOW).with_max_keys(3);
        for host in 1..=3u8 {
            limiter.allow(IpAddr::from([203, 0, 113, host]), start);
        }
        let fruitless = limiter.allow(ip("198.51.100.4"), start + Duration::from_millis(59_900));

        let during_the_backoff =
            limiter.allow(ip("198.51.100.5"), start + Duration::from_millis(60_500));
        let after_the_backoff =
            limiter.allow(ip("198.51.100.6"), start + Duration::from_millis(61_000));

        assert!(!fruitless);
        assert!(!during_the_backoff);
        assert!(after_the_backoff);
        let hits = limiter.state.lock().unwrap();
        assert_eq!(hits.by_key.len(), 1);
        assert!(hits.fruitless_prune_at.is_none());
    }

    #[test]
    fn a_known_key_keeps_its_budget_while_the_full_map_backs_off() {
        let start = Instant::now();
        let limiter = RateLimiter::new(5, WINDOW).with_max_keys(2);
        limiter.allow(ip("203.0.113.1"), start);
        limiter.allow(ip("203.0.113.2"), start);
        limiter.allow(ip("198.51.100.4"), start + Duration::from_millis(100));

        assert!(limiter.allow(ip("203.0.113.1"), start + Duration::from_millis(200)));
    }

    #[test]
    fn the_background_prune_frees_room_for_new_keys_during_the_backoff() {
        let start = Instant::now();
        let limiter = RateLimiter::new(5, WINDOW).with_max_keys(2);
        limiter.allow(ip("203.0.113.1"), start);
        limiter.allow(ip("203.0.113.2"), start);
        let fruitless = limiter.allow(ip("198.51.100.4"), start + Duration::from_secs(59));
        limiter.prune(start + Duration::from_secs(61));

        let new_key = limiter.allow(ip("198.51.100.5"), start + Duration::from_millis(61_100));

        assert!(!fruitless);
        assert!(new_key);
    }

    #[test]
    fn a_flood_of_new_keys_at_the_cap_prunes_at_most_once_a_second() {
        let start = Instant::now();
        let limiter = RateLimiter::new(5, WINDOW).with_max_keys(1_000);
        for host in 0..1_000u32 {
            limiter.allow(IpAddr::from(host.to_be_bytes()), start);
        }

        let began = Instant::now();
        for host in 0..20_000u32 {
            let refused = limiter.allow(
                IpAddr::from((host + 1_000_000).to_be_bytes()),
                start + Duration::from_millis(u64::from(host % 900)),
            );
            assert!(!refused);
        }

        assert!(began.elapsed() < Duration::from_secs(5));
        let hits = limiter.state.lock().unwrap();
        assert_eq!(hits.by_key.len(), 1_000);
        assert_eq!(hits.fruitless_prune_at, Some(start));
    }

    #[test]
    fn the_backoff_ends_after_one_second_even_when_nothing_else_changes() {
        let start = Instant::now();
        let limiter = RateLimiter::new(5, WINDOW).with_max_keys(1);
        limiter.allow(ip("203.0.113.1"), start);
        assert!(!limiter.allow(ip("198.51.100.4"), start + Duration::from_secs(10)));

        assert!(!limiter.allow(ip("198.51.100.5"), start + Duration::from_millis(10_999)));
        assert!(!limiter.allow(ip("198.51.100.6"), start + Duration::from_secs(11)));
        assert!(limiter.allow(ip("198.51.100.7"), start + Duration::from_secs(71)));
    }

    async fn statuses(method: Method, paths: &[&str], times: usize) -> Vec<StatusCode> {
        use tower::ServiceExt;
        let router = axum::Router::new()
            .route("/oauth/introspect", axum::routing::post(|| async { "ok" }))
            .route("/oauth/authorize", axum::routing::get(|| async { "ok" }))
            .route("/oauth/token", axum::routing::post(|| async { "ok" }))
            .route("/oauth/revoke", axum::routing::post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(
                RateLimit::new(None, Environment::Production),
                limit,
            ));
        let mut statuses = Vec::new();
        for path in paths.iter().cycle().take(times) {
            let request = Request::builder()
                .method(method.clone())
                .uri(*path)
                .body(axum::body::Body::empty())
                .unwrap();
            statuses.push(router.clone().oneshot(request).await.unwrap().status());
        }
        statuses
    }

    #[tokio::test]
    async fn the_introspection_takes_six_hundred_a_minute_per_ip() {
        let statuses = statuses(Method::POST, &["/oauth/introspect"], 601).await;

        assert!(
            statuses[..600]
                .iter()
                .all(|status| *status == StatusCode::OK)
        );
        assert_eq!(statuses[600], StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn only_introspections_with_a_wrong_secret_spend_the_budgets() {
        use tower::ServiceExt;
        const SECRET: &str = "an-introspection-secret-of-32-chars!!";
        let router = axum::Router::new()
            .route("/oauth/introspect", axum::routing::post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(
                RateLimit::new(Some(SECRET), Environment::Production),
                limit,
            ));
        let call = |secret: &'static str| {
            let router = router.clone();
            async move {
                let request = Request::post("/oauth/introspect")
                    .header(AUTHORIZATION, format!("Bearer {secret}"))
                    .body(axum::body::Body::empty())
                    .unwrap();
                router.oneshot(request).await.unwrap().status()
            }
        };

        for _ in 0..INTROSPECT_LIMIT {
            assert_eq!(call("wrong").await, StatusCode::OK);
        }

        assert_eq!(call("wrong").await, StatusCode::TOO_MANY_REQUESTS);
        for _ in 0..INTROSPECT_LIMIT {
            assert_eq!(call(SECRET).await, StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn only_the_mcp_s_assistant_calls_skip_the_ip_budget_of_adding_members() {
        use tower::ServiceExt;
        const SECRET: &str = "an-introspection-secret-of-32-chars!!";
        let router = axum::Router::new()
            .route("/members", axum::routing::post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(
                RateLimit::new(Some(SECRET), Environment::Production),
                limit,
            ));
        let call = |token: &'static str, secret: Option<&'static str>| {
            let router = router.clone();
            async move {
                let mut request =
                    Request::post("/members").header(AUTHORIZATION, format!("Bearer {token}"));
                if let Some(secret) = secret {
                    request = request.header(MCP_SECRET_HEADER, secret);
                }
                let request = request.body(axum::body::Body::empty()).unwrap();
                router.oneshot(request).await.unwrap().status()
            }
        };

        for _ in 0..LIMIT * 2 {
            assert_eq!(call("sca_token", Some(SECRET)).await, StatusCode::OK);
        }
        for _ in 0..LIMIT {
            assert_eq!(call("sca_token", Some("wrong")).await, StatusCode::OK);
        }
        assert_eq!(
            call("sca_token", Some("wrong")).await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(call("sca_token", None).await, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            call("key", Some(SECRET)).await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(call("sca_token", Some(SECRET)).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn the_authorization_takes_thirty_a_minute_per_ip() {
        let authorize = statuses(Method::GET, &["/oauth/authorize"], 31).await;

        assert!(
            authorize[..30]
                .iter()
                .all(|status| *status == StatusCode::OK)
        );
        assert_eq!(authorize[30], StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn the_token_and_the_revocation_share_120_a_minute_per_ip() {
        let calls = statuses(Method::POST, &["/oauth/token", "/oauth/revoke"], 122).await;

        assert!(calls[..120].iter().all(|status| *status == StatusCode::OK));
        assert_eq!(calls[120..], [StatusCode::TOO_MANY_REQUESTS; 2]);
    }
}
