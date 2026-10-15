use std::collections::BTreeSet;

use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

const SESSION_COOKIE: &str = "session";
const CLEARED_SESSION_COOKIE: &str = "session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    Anonymous,
    User {
        user_id: Uuid,
        session_id: Uuid,
    },
    Integration {
        key_id: Uuid,
        company_id: Uuid,
        permissions: BTreeSet<String>,
    },
}

enum Credential<'a> {
    None,
    Key(&'a str),
    Session(&'a str),
}

pub async fn authenticate(
    State(pool): State<PgPool>,
    mut request: Request,
    next: Next,
) -> Response {
    let identity = match credential(request.headers()) {
        Credential::None => Ok(Some(Identity::Anonymous)),
        Credential::Key(key) => by_key(&pool, key).await,
        Credential::Session(token) => match by_session(&pool, token).await {
            Ok(None) => return expired_session(),
            other => other,
        },
    };

    match identity {
        Ok(Some(identity)) => {
            request.extensions_mut().insert(identity);
            next.run(request).await
        }
        Ok(None) => UseCaseError::Unauthenticated.into_response(),
        Err(error) => UseCaseError::Repository(error).into_response(),
    }
}

fn credential(headers: &HeaderMap) -> Credential<'_> {
    if let Some(key) = headers.get(AUTHORIZATION).and_then(bearer) {
        return Credential::Key(key);
    }
    session_token(headers).map_or(Credential::None, Credential::Session)
}

fn bearer(value: &HeaderValue) -> Option<&str> {
    let value = value.to_str().ok()?.trim();
    let (scheme, key) = value.split_once(' ').unwrap_or((value, ""));
    scheme.eq_ignore_ascii_case("bearer").then(|| key.trim())
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| name.trim() == SESSION_COOKIE)
        .map(|(_, token)| token.trim())
}

async fn by_key(pool: &PgPool, key: &str) -> Result<Option<Identity>, RepositoryError> {
    Ok(auth::authenticate_key(pool, key)
        .await?
        .map(|key| Identity::Integration {
            key_id: key.key_id,
            company_id: key.company_id,
            permissions: key.permissions,
        }))
}

async fn by_session(pool: &PgPool, token: &str) -> Result<Option<Identity>, RepositoryError> {
    Ok(auth::authenticate_session(pool, token)
        .await?
        .map(|session| Identity::User {
            user_id: session.user_id,
            session_id: session.session_id,
        }))
}

fn expired_session() -> Response {
    let mut response = UseCaseError::Unauthenticated.into_response();
    response
        .headers_mut()
        .insert(SET_COOKIE, HeaderValue::from_static(CLEARED_SESSION_COOKIE));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.append(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn reads_the_session_cookie_among_others() {
        let headers = headers(&[("cookie", "theme=dark; session=abc ; other=1")]);

        assert_eq!(session_token(&headers), Some("abc"));
    }

    #[test]
    fn a_cookie_that_only_looks_like_the_session_is_not_it() {
        let headers = headers(&[("cookie", "session_hint=1; xsession=2")]);

        assert_eq!(session_token(&headers), None);
    }

    #[test]
    fn reads_a_bearer_key_in_any_case_of_the_scheme() {
        for value in ["Bearer abc.def", "bearer abc.def", "BEARER  abc.def "] {
            assert_eq!(
                bearer(&HeaderValue::from_str(value).unwrap()),
                Some("abc.def"),
                "{value}"
            );
        }
    }

    #[test]
    fn an_authorization_of_another_scheme_is_no_key() {
        for value in ["Basic abc", "Digest x=1", "abc", "Bearerish abc"] {
            assert_eq!(
                bearer(&HeaderValue::from_str(value).unwrap()),
                None,
                "{value}"
            );
        }
    }

    #[test]
    fn a_bearer_without_a_key_is_an_empty_key() {
        for value in ["Bearer", "Bearer ", "bearer   "] {
            assert_eq!(
                bearer(&HeaderValue::from_str(value).unwrap()),
                Some(""),
                "{value}"
            );
        }
    }

    #[test]
    fn the_key_wins_over_the_cookie() {
        let headers = headers(&[("authorization", "Bearer k"), ("cookie", "session=s")]);

        assert!(matches!(credential(&headers), Credential::Key("k")));
    }

    #[test]
    fn an_authorization_of_another_scheme_is_ignored_and_the_cookie_still_counts() {
        let with_cookie = headers(&[("authorization", "Basic abc"), ("cookie", "session=s")]);
        let alone = headers(&[("authorization", "Basic abc")]);

        assert!(matches!(credential(&with_cookie), Credential::Session("s")));
        assert!(matches!(credential(&alone), Credential::None));
    }

    #[test]
    fn without_a_key_or_the_cookie_the_request_is_anonymous() {
        assert!(matches!(
            credential(&headers(&[("cookie", "theme=dark")])),
            Credential::None
        ));
    }
}
