use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{COOKIE, ORIGIN};
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use shared_kernel::UseCaseError;

const SESSION_COOKIE: &str = "session";

#[derive(Clone)]
pub struct Csrf {
    allowed_origins: Arc<[HeaderValue]>,
}

impl Csrf {
    pub fn new(allowed_origins: &[HeaderValue]) -> Self {
        Self {
            allowed_origins: allowed_origins.into(),
        }
    }

    fn origin_allowed(&self, headers: &HeaderMap) -> bool {
        headers
            .get(ORIGIN)
            .is_some_and(|origin| self.allowed_origins.contains(origin))
    }
}

pub async fn check(State(csrf): State<Csrf>, request: Request, next: Next) -> Response {
    let changes_data = !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );

    if changes_data
        && has_session_cookie(request.headers())
        && !csrf.origin_allowed(request.headers())
    {
        return UseCaseError::Forbidden("csrf").into_response();
    }

    next.run(request).await
}

fn has_session_cookie(headers: &HeaderMap) -> bool {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.split_once('='))
        .any(|(name, _)| name.trim() == SESSION_COOKIE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(values: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in values {
            headers.append(*name, HeaderValue::from_static(value));
        }
        headers
    }

    #[test]
    fn finds_the_session_cookie_among_others() {
        assert!(has_session_cookie(&headers(&[(
            "cookie",
            "theme=dark; session=abc"
        )])));
        assert!(has_session_cookie(&headers(&[
            ("cookie", "theme=dark"),
            ("cookie", "session=abc"),
        ])));
    }

    #[test]
    fn ignores_cookies_with_similar_names() {
        assert!(!has_session_cookie(&headers(&[(
            "cookie",
            "session_hint=1; my_session=abc"
        )])));
        assert!(!has_session_cookie(&headers(&[])));
    }

    #[test]
    fn accepts_only_listed_origins() {
        let csrf = Csrf::new(&[HeaderValue::from_static("https://app.example.com")]);

        assert!(csrf.origin_allowed(&headers(&[("origin", "https://app.example.com")])));
        assert!(!csrf.origin_allowed(&headers(&[("origin", "https://evil.example.com")])));
        assert!(!csrf.origin_allowed(&headers(&[])));
    }
}
