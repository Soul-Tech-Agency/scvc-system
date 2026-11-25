use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};
use shared_kernel::{Caller, CallerKind};
use subtle::ConstantTimeEq;

use crate::middleware::request_id::RequestId;

pub const MEDIA_USER: &str = "mediamtx";

#[derive(Clone)]
pub struct ServiceAuth {
    user: &'static str,
    password_hash: Arc<[u8; 32]>,
}

impl ServiceAuth {
    pub fn new(user: &'static str, password: &str) -> Self {
        Self {
            user,
            password_hash: Arc::new(Sha256::digest(password.as_bytes()).into()),
        }
    }

    fn accepts(&self, authorization: Option<&str>) -> bool {
        let Some((user, password)) = authorization.and_then(basic) else {
            return false;
        };
        let hash: [u8; 32] = Sha256::digest(password.as_bytes()).into();
        let password_matches = bool::from(hash.ct_eq(&*self.password_hash));
        password_matches && user == self.user
    }
}

fn basic(authorization: &str) -> Option<(String, String)> {
    let (scheme, credential) = authorization.trim().split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let decoded = String::from_utf8(STANDARD.decode(credential.trim()).ok()?).ok()?;
    let (user, password) = decoded.split_once(':')?;
    Some((user.to_string(), password.to_string()))
}

pub async fn require(
    State(auth): State<ServiceAuth>,
    mut request: Request,
    next: Next,
) -> Response {
    let authorization = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    if !auth.accepts(authorization) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let request_id = request.extensions().get::<RequestId>().map(|id| id.0);
    request
        .extensions_mut()
        .insert(Caller::new(request_id, CallerKind::Anonymous));
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(user: &str, password: &str) -> String {
        format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))
    }

    #[test]
    fn accepts_only_the_media_user_with_its_password() {
        let auth = ServiceAuth::new(MEDIA_USER, "the-secret");

        assert!(auth.accepts(Some(&header("mediamtx", "the-secret"))));
        assert!(auth.accepts(Some(&format!(
            "basic {}",
            STANDARD.encode("mediamtx:the-secret")
        ))));
        assert!(!auth.accepts(Some(&header("mediamtx", "the-secreT"))));
        assert!(!auth.accepts(Some(&header("mediamtx", "the-secret-and-more"))));
        assert!(!auth.accepts(Some(&header("remux", "the-secret"))));
        assert!(!auth.accepts(Some(&header("mediamtx", ""))));
        assert!(!auth.accepts(Some("Bearer the-secret")));
        assert!(!auth.accepts(Some("Basic not-base64!")));
        assert!(!auth.accepts(Some(&format!("Basic {}", STANDARD.encode("the-secret")))));
        assert!(!auth.accepts(None));
    }
}
