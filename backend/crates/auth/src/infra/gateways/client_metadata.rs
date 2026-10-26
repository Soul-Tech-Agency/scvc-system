use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::{Client, StatusCode, Url, redirect};
use serde::Deserialize;
use shared_kernel::UseCaseError;

use crate::application::gateways::client_metadata::{ClientMetadata, ClientMetadataGateway};

const SERVICE: &str = "client_metadata";
const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BYTES: usize = 5 * 1024;
const CACHE_TTL: Duration = Duration::from_secs(10 * 60);
const CACHE_CAPACITY: usize = 100;

fn failed(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> UseCaseError {
    UseCaseError::Gateway {
        service: SERVICE,
        source: source.into(),
    }
}

#[derive(Deserialize)]
struct Document {
    client_id: String,
    client_name: Option<String>,
    #[serde(default)]
    redirect_uris: Vec<String>,
    token_endpoint_auth_method: Option<String>,
}

pub struct HttpClientMetadataGateway {
    client: Client,
    scheme: &'static str,
    cache: Mutex<HashMap<String, (Instant, ClientMetadata)>>,
}

impl HttpClientMetadataGateway {
    pub fn new() -> Result<Self, UseCaseError> {
        Self::build(TIMEOUT, "https")
    }

    fn build(timeout: Duration, scheme: &'static str) -> Result<Self, UseCaseError> {
        let client = Client::builder()
            .timeout(timeout)
            .connect_timeout(timeout)
            .redirect(redirect::Policy::none())
            .build()
            .map_err(failed)?;
        Ok(Self {
            client,
            scheme,
            cache: Mutex::new(HashMap::new()),
        })
    }

    fn cached(&self, client_id: &str) -> Option<ClientMetadata> {
        let cache = self.cache.lock().ok()?;
        cache
            .get(client_id)
            .filter(|(at, _)| at.elapsed() < CACHE_TTL)
            .map(|(_, metadata)| metadata.clone())
    }

    fn remember(&self, client_id: &str, metadata: &ClientMetadata) {
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };
        if cache.len() >= CACHE_CAPACITY {
            cache.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        }
        if cache.len() >= CACHE_CAPACITY {
            cache.clear();
        }
        cache.insert(client_id.to_string(), (Instant::now(), metadata.clone()));
    }

    async fn download(&self, client_id: &str) -> Result<ClientMetadata, UseCaseError> {
        let url = Url::parse(client_id).map_err(failed)?;
        if url.scheme() != self.scheme || url.username() != "" || url.password().is_some() {
            return Err(failed("the client id is not an https url"));
        }
        let mut response = self
            .client
            .get(url)
            .header("accept", "application/json")
            .send()
            .await
            .map_err(failed)?;
        if response.status() != StatusCode::OK {
            return Err(failed(format!("answered {}", response.status())));
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_BYTES as u64)
        {
            return Err(failed("the client document is too large"));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(failed)? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_BYTES {
                return Err(failed("the client document is too large"));
            }
        }
        let document: Document = serde_json::from_slice(&body).map_err(failed)?;
        Ok(ClientMetadata {
            client_id: document.client_id,
            client_name: document.client_name,
            redirect_uris: document.redirect_uris,
            token_endpoint_auth_method: document.token_endpoint_auth_method,
        })
    }
}

#[async_trait]
impl ClientMetadataGateway for HttpClientMetadataGateway {
    async fn fetch(&self, client_id: &str) -> Result<ClientMetadata, UseCaseError> {
        if let Some(metadata) = self.cached(client_id) {
            return Ok(metadata);
        }
        match self.download(client_id).await {
            Ok(metadata) => {
                self.remember(client_id, &metadata);
                Ok(metadata)
            }
            Err(error) => {
                let host = Url::parse(client_id)
                    .ok()
                    .and_then(|url| url.host_str().map(str::to_string));
                tracing::warn!(
                    host = host.as_deref().unwrap_or("-"),
                    "client metadata fetch failed"
                );
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::http::header::LOCATION;
    use axum::response::IntoResponse;
    use axum::routing::get;

    use super::*;

    async fn serve(router: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        format!("http://{address}")
    }

    fn gateway() -> HttpClientMetadataGateway {
        HttpClientMetadataGateway::build(Duration::from_secs(2), "http").unwrap()
    }

    #[tokio::test]
    async fn reads_the_client_document() {
        let base = serve(Router::new().route(
            "/metadata",
            get(|| async {
                axum::Json(serde_json::json!({
                    "client_id": "https://claude.ai/oauth/mcp-oauth-client-metadata",
                    "client_name": "Claude",
                    "redirect_uris": ["https://claude.ai/api/mcp/auth_callback"],
                    "token_endpoint_auth_method": "none",
                    "grant_types": ["authorization_code", "refresh_token"],
                }))
            }),
        ))
        .await;

        let document = gateway().fetch(&format!("{base}/metadata")).await.unwrap();

        assert_eq!(document.client_name.as_deref(), Some("Claude"));
        assert_eq!(
            document.redirect_uris,
            ["https://claude.ai/api/mcp/auth_callback"]
        );
        assert_eq!(document.token_endpoint_auth_method.as_deref(), Some("none"));
    }

    #[tokio::test]
    async fn caches_the_client_document_per_client_id() {
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = hits.clone();
        let base = serve(Router::new().route(
            "/metadata",
            get(move || {
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                async {
                    axum::Json(serde_json::json!({
                        "client_id": "https://claude.ai/oauth/mcp-oauth-client-metadata",
                        "redirect_uris": ["https://claude.ai/api/mcp/auth_callback"],
                    }))
                }
            }),
        ))
        .await;
        let gateway = gateway();
        let client_id = format!("{base}/metadata");

        let first = gateway.fetch(&client_id).await.unwrap();
        let second = gateway.fetch(&client_id).await.unwrap();

        assert_eq!(first, second);
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn never_caches_a_failed_fetch_nor_serves_one_client_document_for_another() {
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = hits.clone();
        let base = serve(Router::new().route(
            "/{name}",
            get(
                move |axum::extract::Path(name): axum::extract::Path<String>| {
                    let hit = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    async move {
                        if hit == 0 {
                            return StatusCode::SERVICE_UNAVAILABLE.into_response();
                        }
                        axum::Json(serde_json::json!({
                            "client_id": format!("https://claude.ai/{name}"),
                            "redirect_uris": ["https://claude.ai/api/mcp/auth_callback"],
                        }))
                        .into_response()
                    }
                },
            ),
        ))
        .await;
        let gateway = gateway();

        assert!(gateway.fetch(&format!("{base}/a")).await.is_err());
        let a = gateway.fetch(&format!("{base}/a")).await.unwrap();
        let b = gateway.fetch(&format!("{base}/b")).await.unwrap();

        assert_eq!(a.client_id, "https://claude.ai/a");
        assert_eq!(b.client_id, "https://claude.ai/b");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn refuses_a_redirect_an_error_a_large_or_a_malformed_document() {
        let base = serve(
            Router::new()
                .route(
                    "/moved",
                    get(|| async {
                        (StatusCode::FOUND, [(LOCATION, "http://127.0.0.1:1/x")]).into_response()
                    }),
                )
                .route("/missing", get(|| async { StatusCode::NOT_FOUND }))
                .route("/large", get(|| async { "x".repeat(MAX_BYTES + 1) }))
                .route("/text", get(|| async { "not json" })),
        )
        .await;

        for path in ["/moved", "/missing", "/large", "/text"] {
            assert!(
                matches!(
                    gateway().fetch(&format!("{base}{path}")).await,
                    Err(UseCaseError::Gateway {
                        service: "client_metadata",
                        ..
                    })
                ),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn the_real_gateway_asks_only_https() {
        let gateway = HttpClientMetadataGateway::new().unwrap();

        for client_id in ["http://claude.ai/metadata", "https://u:p@claude.ai/m", "x"] {
            assert!(gateway.fetch(client_id).await.is_err(), "{client_id}");
        }
    }
}
