use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::tools::{Assistant, State as ToolState};

const ACCESS_TOKEN_PREFIX: &str = "sca_";

#[derive(Clone)]
struct Auth {
    config: Arc<Config>,
    tools: Arc<ToolState>,
}

pub fn router(config: Config, tools: ToolState, shutdown: CancellationToken) -> Router {
    let config = Arc::new(config);
    let tools = Arc::new(tools);
    let host = config.public_url.host_str().unwrap_or_default().to_owned();
    let authority = match config.public_url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.clone(),
    };
    let assistant = Assistant {
        state: tools.clone(),
    };
    let mcp = StreamableHttpService::new(
        move || Ok(assistant.clone()),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            .with_allowed_hosts([host, authority])
            .with_cancellation_token(shutdown),
    );
    let auth = Auth {
        config: config.clone(),
        tools,
    };
    let metadata = get(protected_resource_metadata).with_state(config.clone());
    Router::new()
        .route_service(config.mcp_path(), mcp)
        .route_layer(middleware::from_fn_with_state(auth, authenticate))
        .route(&config.resource_metadata_path(), metadata.clone())
        .route("/.well-known/oauth-protected-resource", metadata)
}

const SCOPES: &str = "read full";

async fn protected_resource_metadata(State(config): State<Arc<Config>>) -> Response {
    Json(json!({
        "resource": config.resource(),
        "authorization_servers": [config.authorization_server.as_str().trim_end_matches('/')],
        "bearer_methods_supported": ["header"],
        "scopes_supported": SCOPES.split(' ').collect::<Vec<_>>(),
        "resource_name": "SCVC Sistemas",
    }))
    .into_response()
}

fn bearer(request: &Request) -> Option<&str> {
    request
        .headers()
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .split_once(' ')
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim())
        .filter(|token| token.starts_with(ACCESS_TOKEN_PREFIX))
}

fn unauthorized(config: &Config, invalid_token: bool) -> Response {
    let mut challenge = format!(
        "Bearer resource_metadata=\"{}\", scope=\"{SCOPES}\"",
        config.resource_metadata_url()
    );
    if invalid_token {
        challenge.push_str(", error=\"invalid_token\"");
    }
    let mut response = StatusCode::UNAUTHORIZED.into_response();
    if let Ok(value) = HeaderValue::from_str(&challenge) {
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, value);
    }
    response
}

async fn authenticate(State(auth): State<Auth>, mut request: Request, next: Next) -> Response {
    let address = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::from([0, 0, 0, 0]), |ConnectInfo(peer)| peer.ip());
    let limiter = &auth.tools.limiter;
    let presented = request.headers().contains_key(header::AUTHORIZATION);
    let Some(token) = bearer(&request).map(str::to_owned) else {
        if !presented {
            return unauthorized(&auth.config, false);
        }
        if limiter.address_blocked(address) {
            return (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, "60")]).into_response();
        }
        limiter.address_failed(address);
        return unauthorized(&auth.config, true);
    };
    if auth.tools.rejected.contains(&token) {
        limiter.address_failed(address);
        return unauthorized(&auth.config, true);
    }
    match auth
        .tools
        .api
        .introspect(&token, auth.config.resource())
        .await
    {
        Ok(Some(identity)) => {
            request.extensions_mut().insert(identity);
            next.run(request).await
        }
        Ok(None) => {
            auth.tools.rejected.insert(&token);
            limiter.address_failed(address);
            unauthorized(&auth.config, true)
        }
        Err(error) => {
            tracing::error!(error = %error.without_url(), "introspection failed");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SCOPES;

    #[test]
    fn the_advertised_scopes_are_the_ones_the_api_offers() {
        let source =
            include_str!("../../crates/auth/src/enterprise/value_objects/assistant_scope.rs");
        let offered = source
            .lines()
            .find(|line| line.contains("pub const OFFERED"))
            .expect("AssistantScope::OFFERED");
        let names: Vec<String> = offered
            .split("AssistantScope::")
            .skip(1)
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .collect::<String>()
                    .to_lowercase()
            })
            .collect();
        assert_eq!(
            names.join(" "),
            SCOPES,
            "SCOPES in mcp/src/http.rs differs from AssistantScope::OFFERED in the auth crate: update it"
        );
    }
}
