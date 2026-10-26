use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, StatusCode, Url, redirect};
use serde::Deserialize;
use shared_kernel::UseCaseError;

use crate::application::gateways::client_metadata::{ClientMetadata, ClientMetadataGateway};

const SERVICE: &str = "client_metadata";
const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BYTES: usize = 5 * 1024;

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
        Ok(Self { client, scheme })
    }
}

#[async_trait]
impl ClientMetadataGateway for HttpClientMetadataGateway {
    async fn fetch(&self, client_id: &str) -> Result<ClientMetadata, UseCaseError> {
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
