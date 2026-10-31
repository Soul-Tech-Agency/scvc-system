use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, StatusCode, Url, redirect};
use shared_kernel::UseCaseError;
use weighing::{
    MAX_MANIFEST_BYTES, SCALE_PROGRAM_SERVICE, ScaleProgramManifest, ScaleProgramSource,
};

const MANIFEST: &str = "download.json";
const MANIFEST_PATH: &str = "latest/download/download.json";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REDIRECTS: usize = 3;

/// ADR 0010 Amendment 1: the only hosts a redirect may lead to. A constant on
/// purpose: if GitHub moves its CDN, the endpoint answers 502 and logs the host.
const GITHUB_HOSTS: &[&str] = &[
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];

const GITHUB: RedirectRule = RedirectRule {
    scheme: "https",
    hosts: GITHUB_HOSTS,
    port: None,
};

/// Which redirects the gateway follows: at most `MAX_REDIRECTS`, each to
/// `scheme`, one of `hosts` (exact match), and `port` (`None`: the default one),
/// without credentials in the URL.
#[derive(Debug, Clone, Copy)]
struct RedirectRule {
    scheme: &'static str,
    hosts: &'static [&'static str],
    port: Option<u16>,
}

impl RedirectRule {
    fn refusal(&self, target: &Url, redirects: usize) -> Option<String> {
        if redirects > MAX_REDIRECTS {
            return Some(format!("more than {MAX_REDIRECTS} redirects"));
        }
        if target.scheme() != self.scheme {
            return Some(format!("a redirect to the scheme {}", target.scheme()));
        }
        let host = target.host_str().unwrap_or_default();
        if !self.hosts.contains(&host) {
            return Some(format!(
                "a redirect to the host {host}, outside the allowlist"
            ));
        }
        if target.port() != self.port {
            let port = target
                .port()
                .map_or_else(|| "default".to_string(), |port| port.to_string());
            return Some(format!("a redirect to the port {port} of {host}"));
        }
        if !target.username().is_empty() || target.password().is_some() {
            return Some(format!("a redirect with credentials to {host}"));
        }
        None
    }

    fn policy(self) -> redirect::Policy {
        redirect::Policy::custom(move |attempt| {
            match self.refusal(attempt.url(), attempt.previous().len()) {
                None => attempt.follow(),
                Some(reason) => {
                    tracing::warn!(
                        service = SCALE_PROGRAM_SERVICE,
                        reason = %reason,
                        "the downloads host redirected outside the rule"
                    );
                    attempt.error(reason)
                }
            }
        })
    }
}

pub struct HttpScaleProgramHost {
    client: Client,
    base_url: String,
    manifest_url: Url,
}

impl fmt::Debug for HttpScaleProgramHost {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpScaleProgramHost")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl HttpScaleProgramHost {
    pub fn new(base_url: String) -> Result<Self, UseCaseError> {
        Self::with_rule(base_url, GITHUB)
    }

    fn with_rule(base_url: String, rule: RedirectRule) -> Result<Self, UseCaseError> {
        let manifest_url = Url::parse(&format!("{base_url}/{MANIFEST_PATH}"))
            .map_err(|_| gateway("the base URL is not a URL"))?;
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(TOTAL_TIMEOUT)
            .redirect(rule.policy())
            .build()
            .map_err(|error| gateway(error.without_url()))?;
        Ok(Self {
            client,
            base_url,
            manifest_url,
        })
    }
}

#[async_trait]
impl ScaleProgramSource for HttpScaleProgramHost {
    async fn latest(&self) -> Result<ScaleProgramManifest, UseCaseError> {
        let mut response = self
            .client
            .get(self.manifest_url.clone())
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(
                    service = SCALE_PROGRAM_SERVICE,
                    timeout = error.is_timeout(),
                    connect = error.is_connect(),
                    redirect = error.is_redirect(),
                    "the downloads host could not be read"
                );
                gateway(error.without_url())
            })?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Ok(ScaleProgramManifest::NotPublished),
            status => return Err(gateway(format!("{MANIFEST} answered {status}"))),
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_MANIFEST_BYTES as u64)
        {
            return Err(gateway(too_large()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| gateway(error.without_url()))?
        {
            if body.len() + chunk.len() > MAX_MANIFEST_BYTES {
                return Err(gateway(too_large()));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(ScaleProgramManifest::Published {
            base_url: self.base_url.clone(),
            body,
        })
    }
}

pub struct UnconfiguredScaleProgramHost;

#[async_trait]
impl ScaleProgramSource for UnconfiguredScaleProgramHost {
    async fn latest(&self) -> Result<ScaleProgramManifest, UseCaseError> {
        Ok(ScaleProgramManifest::NotConfigured)
    }
}

fn too_large() -> String {
    format!("{MANIFEST} is larger than {MAX_MANIFEST_BYTES} bytes")
}

fn gateway(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> UseCaseError {
    UseCaseError::Gateway {
        service: SCALE_PROGRAM_SERVICE,
        source: source.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::Body;
    use axum::extract::State;
    use axum::http::{HeaderMap, Response, Uri};

    use super::*;

    const LATEST: &str = "/releases/latest/download/download.json";
    const TAG: &str = "/releases/download/scale-app-v1.2.0/download.json";
    const CDN: &str = "/cdn/download.json";
    const MANIFEST_BODY: &str = r#"{"schema":1}"#;

    type Answer = Arc<dyn Fn(&str) -> (Duration, Response<Body>) + Send + Sync>;

    #[derive(Clone)]
    struct Host {
        answer: Answer,
        requests: Arc<Mutex<Vec<(String, HeaderMap)>>>,
    }

    impl Host {
        fn paths(&self) -> Vec<String> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|(path, _)| path.clone())
                .collect()
        }
    }

    async fn answer(State(host): State<Host>, uri: Uri, headers: HeaderMap) -> Response<Body> {
        host.requests
            .lock()
            .unwrap()
            .push((uri.path().to_string(), headers));
        let (delay, response) = (host.answer)(uri.path());
        tokio::time::sleep(delay).await;
        response
    }

    async fn serve(
        answer_with: impl Fn(&str) -> (Duration, Response<Body>) + Send + Sync + 'static,
    ) -> (SocketAddr, Host) {
        let host = Host {
            answer: Arc::new(answer_with),
            requests: Arc::new(Mutex::new(Vec::new())),
        };
        let router = Router::new()
            .fallback(self::answer)
            .with_state(host.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (address, host)
    }

    fn now(response: Response<Body>) -> (Duration, Response<Body>) {
        (Duration::ZERO, response)
    }

    fn reply(status: u16, body: impl Into<Body>) -> Response<Body> {
        Response::builder()
            .status(status)
            .body(body.into())
            .unwrap()
    }

    fn redirect_to(location: impl AsRef<str>) -> Response<Body> {
        Response::builder()
            .status(302)
            .header("location", location.as_ref())
            .body(Body::empty())
            .unwrap()
    }

    fn base(address: SocketAddr) -> String {
        format!("http://{address}/releases")
    }

    /// The production rule with the fixture's scheme, host, and port: the
    /// fixture is plain HTTP on 127.0.0.1, so the GitHub rule itself is
    /// tested without a network in `the_github_rule_*`.
    fn local_rule(address: SocketAddr) -> RedirectRule {
        RedirectRule {
            scheme: "http",
            hosts: &["127.0.0.1"],
            port: Some(address.port()),
        }
    }

    async fn latest(address: SocketAddr) -> Result<ScaleProgramManifest, UseCaseError> {
        HttpScaleProgramHost::with_rule(base(address), local_rule(address))
            .unwrap()
            .latest()
            .await
    }

    fn reason(result: Result<ScaleProgramManifest, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Gateway { service, source }) => {
                assert_eq!(service, "scale_program_host");
                let mut text = source.to_string();
                let mut cause = source.source();
                while let Some(error) = cause {
                    text.push_str(": ");
                    text.push_str(&error.to_string());
                    cause = error.source();
                }
                text
            }
            other => panic!("expected a gateway error, got {other:?}"),
        }
    }

    fn published(address: SocketAddr) -> ScaleProgramManifest {
        ScaleProgramManifest::Published {
            base_url: base(address),
            body: MANIFEST_BODY.as_bytes().to_vec(),
        }
    }

    fn assert_no_credentials_or_company(host: &Host) {
        for (path, headers) in host.requests.lock().unwrap().iter() {
            for header in ["authorization", "cookie", "x-company-id"] {
                assert!(!headers.contains_key(header), "{header} on {path}");
            }
        }
    }

    #[test]
    fn the_github_rule_follows_only_https_on_the_default_port_of_the_listed_hosts() {
        let allowed = [
            "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/download.json",
            "https://github.com:443/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/download.json",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1?sp=r&sig=x",
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/1?X-Amz-Signature=x",
        ];
        for url in allowed {
            assert_eq!(GITHUB.refusal(&Url::parse(url).unwrap(), 1), None, "{url}");
        }
        let refused = [
            ("http://github.com/a", "a redirect to the scheme http"),
            ("ftp://github.com/a", "a redirect to the scheme ftp"),
            (
                "https://github.com:8443/a",
                "a redirect to the port 8443 of github.com",
            ),
            (
                "https://objects.githubusercontent.com:80/a",
                "a redirect to the port 80 of objects.githubusercontent.com",
            ),
            (
                "https://evil.example.com/a",
                "a redirect to the host evil.example.com, outside the allowlist",
            ),
            (
                "https://github.com.evil.example.com/a",
                "a redirect to the host github.com.evil.example.com, outside the allowlist",
            ),
            (
                "https://evil.githubusercontent.com/a",
                "a redirect to the host evil.githubusercontent.com, outside the allowlist",
            ),
            (
                "https://www.github.com/a",
                "a redirect to the host www.github.com, outside the allowlist",
            ),
            (
                "https://140.82.112.3/a",
                "a redirect to the host 140.82.112.3, outside the allowlist",
            ),
            (
                "https://user:secret@github.com/a",
                "a redirect with credentials to github.com",
            ),
        ];
        for (url, expected) in refused {
            assert_eq!(
                GITHUB.refusal(&Url::parse(url).unwrap(), 1).as_deref(),
                Some(expected),
                "{url}"
            );
        }
    }

    #[test]
    fn the_github_rule_follows_at_most_3_redirects() {
        let url = Url::parse("https://github.com/a").unwrap();

        for redirects in 1..=3 {
            assert_eq!(GITHUB.refusal(&url, redirects), None, "{redirects}");
        }
        assert_eq!(
            GITHUB.refusal(&url, 4).as_deref(),
            Some("more than 3 redirects")
        );
    }

    #[tokio::test]
    async fn reads_the_latest_download_json_under_the_base_url_without_credentials_or_company() {
        let (address, host) = serve(|_| now(reply(200, MANIFEST_BODY))).await;

        assert_eq!(latest(address).await.unwrap(), published(address));
        assert_eq!(host.paths(), [LATEST]);
        assert_no_credentials_or_company(&host);
    }

    #[tokio::test]
    async fn follows_latest_to_the_tag_to_the_cdn() {
        let (address, host) = serve(move |path| match path {
            LATEST => now(redirect_to(TAG)),
            TAG => now(redirect_to(CDN)),
            _ => now(reply(200, MANIFEST_BODY)),
        })
        .await;

        assert_eq!(latest(address).await.unwrap(), published(address));
        assert_eq!(host.paths(), [LATEST, TAG, CDN]);
        assert_no_credentials_or_company(&host);
    }

    #[tokio::test]
    async fn follows_3_redirects_and_refuses_a_4th() {
        for (hops, expected) in [(3, true), (4, false)] {
            let (address, host) = serve(move |path| {
                let hop: usize = path
                    .strip_prefix("/hop/")
                    .and_then(|hop| hop.parse().ok())
                    .unwrap_or(0);
                if hop < hops {
                    now(redirect_to(format!("/hop/{}", hop + 1)))
                } else {
                    now(reply(200, MANIFEST_BODY))
                }
            })
            .await;

            let result = latest(address).await;

            if expected {
                assert_eq!(result.unwrap(), published(address));
                assert_eq!(host.paths().len(), 4);
            } else {
                assert!(
                    reason(result).contains("more than 3 redirects"),
                    "{hops} hops"
                );
                assert_eq!(host.paths().len(), 4, "the 4th target is never called");
            }
        }
    }

    #[tokio::test]
    async fn a_redirect_to_another_scheme_is_refused() {
        let (address, host) = serve(|path| match path {
            LATEST => now(redirect_to(format!("https://127.0.0.1{CDN}"))),
            _ => now(reply(200, MANIFEST_BODY)),
        })
        .await;

        assert!(reason(latest(address).await).contains("a redirect to the scheme https"));
        assert_eq!(host.paths(), [LATEST]);
    }

    #[tokio::test]
    async fn a_redirect_to_a_host_outside_the_allowlist_is_refused() {
        let port = Arc::new(Mutex::new(0u16));
        let target_port = port.clone();
        let (address, host) = serve(move |path| match path {
            LATEST => now(redirect_to(format!(
                "http://localhost:{}{CDN}",
                target_port.lock().unwrap()
            ))),
            _ => now(reply(200, MANIFEST_BODY)),
        })
        .await;
        *port.lock().unwrap() = address.port();

        assert!(
            reason(latest(address).await)
                .contains("a redirect to the host localhost, outside the allowlist")
        );
        assert_eq!(host.paths(), [LATEST]);
    }

    #[tokio::test]
    async fn a_redirect_to_another_port_is_refused() {
        let (other, other_host) = serve(|_| now(reply(200, MANIFEST_BODY))).await;
        let (address, host) = serve(move |_| {
            now(redirect_to(format!(
                "http://127.0.0.1:{}{CDN}",
                other.port()
            )))
        })
        .await;

        assert!(reason(latest(address).await).contains(&format!(
            "a redirect to the port {} of 127.0.0.1",
            other.port()
        )));
        assert_eq!(host.paths(), [LATEST]);
        assert!(other_host.paths().is_empty());
    }

    #[tokio::test]
    async fn a_redirect_with_credentials_is_refused() {
        let port = Arc::new(Mutex::new(0u16));
        let target_port = port.clone();
        let (address, host) = serve(move |path| match path {
            LATEST => now(redirect_to(format!(
                "http://user:secret@127.0.0.1:{}{CDN}",
                target_port.lock().unwrap()
            ))),
            _ => now(reply(200, MANIFEST_BODY)),
        })
        .await;
        *port.lock().unwrap() = address.port();

        assert!(reason(latest(address).await).contains("a redirect with credentials to 127.0.0.1"));
        assert_eq!(host.paths(), [LATEST]);
    }

    #[tokio::test]
    async fn the_final_answer_decides_after_redirects() {
        let (missing, _) = serve(move |path| match path {
            LATEST => now(redirect_to(TAG)),
            _ => now(reply(404, "not found")),
        })
        .await;
        assert_eq!(
            latest(missing).await.unwrap(),
            ScaleProgramManifest::NotPublished
        );

        let (failing, _) = serve(move |path| match path {
            LATEST => now(redirect_to(TAG)),
            _ => now(reply(500, "{}")),
        })
        .await;
        assert!(reason(latest(failing).await).contains("download.json answered 500"));
    }

    #[tokio::test]
    async fn a_redirect_without_a_location_is_a_gateway_error() {
        let (address, _) = serve(|_| now(reply(302, ""))).await;

        assert!(reason(latest(address).await).contains("download.json answered 302"));
    }

    #[tokio::test]
    async fn a_404_is_not_published() {
        let (address, _) = serve(|_| now(reply(404, "not found"))).await;

        assert_eq!(
            latest(address).await.unwrap(),
            ScaleProgramManifest::NotPublished
        );
    }

    #[tokio::test]
    async fn any_other_status_is_a_gateway_error() {
        for status in [204, 304, 403, 500, 503] {
            let (address, _) = serve(move |_| now(reply(status, "{}"))).await;

            assert!(
                reason(latest(address).await).contains("download.json answered"),
                "{status}"
            );
        }
    }

    #[tokio::test]
    async fn a_body_over_16_kib_is_refused_with_or_without_its_length() {
        let (declared, _) = serve(|_| now(reply(200, vec![b' '; MAX_MANIFEST_BYTES + 1]))).await;
        assert!(reason(latest(declared).await).contains("larger than 16384 bytes"));

        let (streamed, _) = serve(|_| {
            let chunks = (0..17).map(|_| Ok::<_, std::io::Error>(vec![b' '; 1024]));
            now(reply(
                200,
                Body::from_stream(futures_util::stream::iter(chunks)),
            ))
        })
        .await;
        assert!(reason(latest(streamed).await).contains("larger than 16384 bytes"));

        let (exact, _) = serve(|_| now(reply(200, vec![b' '; MAX_MANIFEST_BYTES]))).await;
        assert!(matches!(
            latest(exact).await.unwrap(),
            ScaleProgramManifest::Published { body, .. } if body.len() == MAX_MANIFEST_BYTES
        ));
    }

    #[tokio::test]
    async fn an_unreachable_host_is_a_gateway_error() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);

        reason(latest(address).await);
    }

    #[tokio::test]
    async fn a_slow_host_times_out_after_5_seconds() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        let started = std::time::Instant::now();

        reason(latest(address).await);

        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(4_900), "{waited:?}");
        assert!(waited < Duration::from_secs(8), "{waited:?}");
    }

    #[tokio::test]
    async fn the_5_seconds_cover_the_whole_redirect_chain() {
        let (address, host) = serve(move |path| match path {
            LATEST => (Duration::from_secs(3), redirect_to(TAG)),
            TAG => (Duration::from_secs(3), redirect_to(CDN)),
            _ => now(reply(200, MANIFEST_BODY)),
        })
        .await;
        let started = std::time::Instant::now();

        let text = reason(latest(address).await);

        let waited = started.elapsed();
        assert!(
            text.contains("timed out") || text.contains("timeout"),
            "{text}"
        );
        assert!(waited >= Duration::from_millis(4_900), "{waited:?}");
        assert!(waited < Duration::from_secs(8), "{waited:?}");
        assert_eq!(host.paths(), [LATEST, TAG]);
    }

    #[tokio::test]
    async fn the_unconfigured_host_answers_not_configured() {
        assert_eq!(
            UnconfiguredScaleProgramHost.latest().await.unwrap(),
            ScaleProgramManifest::NotConfigured
        );
    }
}
