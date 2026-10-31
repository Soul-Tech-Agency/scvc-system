use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, StatusCode, Url, redirect};
use shared_kernel::UseCaseError;
use weighing::{
    MAX_MANIFEST_BYTES, SCALE_PROGRAM_SERVICE, ScaleProgramManifest, ScaleProgramSource,
};

const MANIFEST: &str = "download.json";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(5);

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
        let manifest_url = Url::parse(&format!("{base_url}/{MANIFEST}"))
            .map_err(|_| gateway("the base URL is not a URL"))?;
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(TOTAL_TIMEOUT)
            .redirect(redirect::Policy::none())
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
                    "the downloads host could not be reached"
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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::body::Body;
    use axum::extract::State;
    use axum::http::{HeaderMap, Response, Uri};

    use super::*;

    type Answer = Arc<dyn Fn() -> Response<Body> + Send + Sync>;

    #[derive(Clone)]
    struct Host {
        answer: Answer,
        requests: Arc<AtomicUsize>,
        paths: Arc<std::sync::Mutex<Vec<(String, HeaderMap)>>>,
    }

    async fn answer(State(host): State<Host>, uri: Uri, headers: HeaderMap) -> Response<Body> {
        host.requests.fetch_add(1, Ordering::SeqCst);
        host.paths
            .lock()
            .unwrap()
            .push((uri.path().to_string(), headers));
        (host.answer)()
    }

    async fn serve(
        answer_with: impl Fn() -> Response<Body> + Send + Sync + 'static,
    ) -> (SocketAddr, Host) {
        let host = Host {
            answer: Arc::new(answer_with),
            requests: Arc::new(AtomicUsize::new(0)),
            paths: Arc::new(std::sync::Mutex::new(Vec::new())),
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

    fn reply(status: u16, body: impl Into<Body>) -> Response<Body> {
        Response::builder()
            .status(status)
            .body(body.into())
            .unwrap()
    }

    fn base(address: SocketAddr) -> String {
        format!("http://{address}/scale-app")
    }

    async fn latest(address: SocketAddr) -> Result<ScaleProgramManifest, UseCaseError> {
        HttpScaleProgramHost::new(base(address))
            .unwrap()
            .latest()
            .await
    }

    fn reason(result: Result<ScaleProgramManifest, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Gateway { service, source }) => {
                assert_eq!(service, "scale_program_host");
                source.to_string()
            }
            other => panic!("expected a gateway error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn reads_download_json_under_the_base_url_without_credentials_or_company() {
        let (address, host) = serve(|| reply(200, r#"{"schema":1}"#)).await;

        let manifest = latest(address).await.unwrap();

        assert_eq!(
            manifest,
            ScaleProgramManifest::Published {
                base_url: base(address),
                body: br#"{"schema":1}"#.to_vec(),
            }
        );
        let paths = host.paths.lock().unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].0, "/scale-app/download.json");
        for header in ["authorization", "cookie", "x-company-id"] {
            assert!(!paths[0].1.contains_key(header), "{header}");
        }
    }

    #[tokio::test]
    async fn a_404_is_not_published() {
        let (address, _) = serve(|| reply(404, "not found")).await;

        assert_eq!(
            latest(address).await.unwrap(),
            ScaleProgramManifest::NotPublished
        );
    }

    #[tokio::test]
    async fn any_other_status_is_a_gateway_error() {
        for status in [204, 403, 500, 503] {
            let (address, _) = serve(move || reply(status, "{}")).await;

            assert!(
                reason(latest(address).await).contains("download.json answered"),
                "{status}"
            );
        }
    }

    #[tokio::test]
    async fn a_redirect_is_never_followed() {
        let (target, target_host) = serve(|| reply(200, r#"{"schema":1}"#)).await;
        for status in [301, 302, 307, 308] {
            let location = format!("http://{target}/scale-app/download.json");
            let (address, _) = serve(move || {
                Response::builder()
                    .status(status)
                    .header("location", location.clone())
                    .body(Body::empty())
                    .unwrap()
            })
            .await;

            assert!(
                reason(latest(address).await).contains(&status.to_string()),
                "{status}"
            );
        }
        assert_eq!(target_host.requests.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_body_over_16_kib_is_refused_with_or_without_its_length() {
        let (declared, _) = serve(|| reply(200, vec![b' '; MAX_MANIFEST_BYTES + 1])).await;
        assert!(reason(latest(declared).await).contains("larger than 16384 bytes"));

        let (streamed, _) = serve(|| {
            let chunks = (0..17).map(|_| Ok::<_, std::io::Error>(vec![b' '; 1024]));
            reply(200, Body::from_stream(futures_util::stream::iter(chunks)))
        })
        .await;
        assert!(reason(latest(streamed).await).contains("larger than 16384 bytes"));

        let (exact, _) = serve(|| reply(200, vec![b' '; MAX_MANIFEST_BYTES])).await;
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
    async fn the_unconfigured_host_answers_not_configured() {
        assert_eq!(
            UnconfiguredScaleProgramHost.latest().await.unwrap(),
            ScaleProgramManifest::NotConfigured
        );
    }
}
