use std::fmt;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use chrono::SecondsFormat;
use serde::Deserialize;
use serde_json::json;
use shared_kernel::http::ApiJson;
use shared_kernel::{Caller, UseCaseError};

use crate::application::usecases::media::authorize::{
    AuthorizeMediaRequest, AuthorizeMediaRequestUseCase, MediaDecision,
};

pub const AUTH_PATH: &str = "/internal/media/auth";

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct MediaAuthBody {
    user: String,
    password: String,
    token: String,
    ip: String,
    action: String,
    path: String,
    protocol: String,
    id: String,
    query: String,
    #[serde(rename = "userAgent")]
    user_agent: String,
}

impl fmt::Debug for MediaAuthBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MediaAuthBody")
            .field("user", &self.user)
            .field("password", &"[redacted]")
            .field("token", &"[redacted]")
            .field("ip", &"[redacted]")
            .field("action", &self.action)
            .field("path", &"[redacted]")
            .field("protocol", &self.protocol)
            .field("id", &self.id)
            .field("query", &"[redacted]")
            .field("user_agent", &self.user_agent)
            .finish()
    }
}

pub fn routes() -> Router<Arc<AuthorizeMediaRequestUseCase>> {
    Router::new().route(AUTH_PATH, post(authorize))
}

pub fn answer(decision: MediaDecision) -> Response {
    match decision {
        MediaDecision::Allow {
            expire_at: Some(expire_at),
        } => Json(json!({ "expireAt": expire_at.to_rfc3339_opts(SecondsFormat::Secs, true) }))
            .into_response(),
        MediaDecision::Allow { expire_at: None } => Json(json!({})).into_response(),
        MediaDecision::Unauthorized => StatusCode::UNAUTHORIZED.into_response(),
        MediaDecision::Forbidden => StatusCode::FORBIDDEN.into_response(),
    }
}

async fn authorize(
    State(usecase): State<Arc<AuthorizeMediaRequestUseCase>>,
    caller: Caller,
    ApiJson(body): ApiJson<MediaAuthBody>,
) -> Result<Response, UseCaseError> {
    let response = usecase
        .handle(
            &Caller::system(caller.request_id()),
            AuthorizeMediaRequest {
                user: body.user,
                password: body.password,
                token: body.token,
                ip: body.ip,
                action: body.action,
                path: body.path,
                protocol: body.protocol,
                query: body.query,
            },
        )
        .await?;
    Ok(answer(response.data))
}
