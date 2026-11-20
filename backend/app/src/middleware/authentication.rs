use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum_extra::extract::cookie::CookieJar;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{Authenticator, CompanyAccess};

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
        kind: CompanyKind,
    },
}

#[derive(Clone)]
pub struct AuthenticationState {
    pub authenticator: Arc<dyn Authenticator>,
    pub companies: Arc<dyn CompanyAccess>,
    pub expired_session_cookie: HeaderValue,
}

enum Rejection {
    Unauthenticated,
    StaleSession,
    Internal(RepositoryError),
}

impl From<RepositoryError> for Rejection {
    fn from(error: RepositoryError) -> Self {
        Self::Internal(error)
    }
}

pub async fn authenticate(
    State(state): State<AuthenticationState>,
    mut request: Request,
    next: Next,
) -> Response {
    let identity = match identify(&state, request.headers()).await {
        Ok(identity) => identity,
        Err(Rejection::Unauthenticated) => return UseCaseError::Unauthenticated.into_response(),
        Err(Rejection::StaleSession) => {
            let mut response = UseCaseError::Unauthenticated.into_response();
            response
                .headers_mut()
                .insert(SET_COOKIE, state.expired_session_cookie.clone());
            return response;
        }
        Err(Rejection::Internal(error)) => return super::internal(error),
    };
    if let Identity::User { session_id, .. } = identity {
        request
            .extensions_mut()
            .insert(auth::CurrentSession { id: session_id });
    }
    request.extensions_mut().insert(identity);
    next.run(request).await
}

async fn identify(state: &AuthenticationState, headers: &HeaderMap) -> Result<Identity, Rejection> {
    if let Some(authorization) = headers.get(AUTHORIZATION) {
        let key = authorization
            .to_str()
            .ok()
            .and_then(|value| value.strip_prefix("Bearer "))
            .ok_or(Rejection::Unauthenticated)?;
        let key = state
            .authenticator
            .key(key)
            .await?
            .ok_or(Rejection::Unauthenticated)?;
        let kind = state
            .companies
            .kind(key.company_id)
            .await?
            .ok_or(Rejection::Unauthenticated)?;
        return Ok(Identity::Integration {
            key_id: key.key_id,
            company_id: key.company_id,
            permissions: key.permissions,
            kind,
        });
    }

    let jar = CookieJar::from_headers(headers);
    let Some(cookie) = jar.get(auth::SESSION_COOKIE) else {
        return Ok(Identity::Anonymous);
    };
    let session = state
        .authenticator
        .session(cookie.value())
        .await?
        .ok_or(Rejection::StaleSession)?;
    Ok(Identity::User {
        user_id: session.user_id,
        session_id: session.session_id,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use axum::Router;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;
    use crate::middleware::{KeyIdentity, MemberAccess, SessionIdentity};

    #[derive(Default)]
    pub(crate) struct FakeAuthenticator {
        pub sessions: Vec<(String, SessionIdentity)>,
        pub keys: Vec<(String, KeyIdentity)>,
        pub fail: bool,
        pub seen: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl Authenticator for FakeAuthenticator {
        async fn session(&self, token: &str) -> Result<Option<SessionIdentity>, RepositoryError> {
            self.seen.lock().unwrap().push(format!("session:{token}"));
            if self.fail {
                return Err(RepositoryError::Unexpected("down".into()));
            }
            Ok(self
                .sessions
                .iter()
                .find(|(t, _)| t == token)
                .map(|(_, s)| s.clone()))
        }

        async fn key(&self, key: &str) -> Result<Option<KeyIdentity>, RepositoryError> {
            self.seen.lock().unwrap().push(format!("key:{key}"));
            if self.fail {
                return Err(RepositoryError::Unexpected("down".into()));
            }
            Ok(self
                .keys
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, i)| i.clone()))
        }
    }

    #[derive(Default)]
    pub(crate) struct FakeCompanies {
        pub members: Vec<(Uuid, Uuid, MemberAccess)>,
        pub kinds: Vec<(Uuid, CompanyKind)>,
        pub fail: bool,
    }

    #[async_trait]
    impl CompanyAccess for FakeCompanies {
        async fn membership(
            &self,
            company_id: Uuid,
            user_id: Uuid,
        ) -> Result<Option<MemberAccess>, RepositoryError> {
            if self.fail {
                return Err(RepositoryError::Unexpected("down".into()));
            }
            Ok(self
                .members
                .iter()
                .find(|(c, u, _)| *c == company_id && *u == user_id)
                .map(|(_, _, access)| access.clone()))
        }

        async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, RepositoryError> {
            if self.fail {
                return Err(RepositoryError::Unexpected("down".into()));
            }
            Ok(self
                .kinds
                .iter()
                .find(|(c, _)| *c == company_id)
                .map(|(_, k)| *k))
        }
    }

    fn app(authenticator: Arc<FakeAuthenticator>, companies: FakeCompanies) -> Router {
        Router::new()
            .route(
                "/probe",
                get(|request: Request| async move {
                    format!("{:?}", request.extensions().get::<Identity>().unwrap())
                }),
            )
            .layer(axum::middleware::from_fn_with_state(
                AuthenticationState {
                    authenticator,
                    companies: Arc::new(companies),
                    expired_session_cookie: HeaderValue::from_static("session=; Max-Age=0"),
                },
                authenticate,
            ))
    }

    async fn call(app: Router, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
        let mut builder = axum::http::Request::builder().uri("/probe");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let response = app
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, headers, String::from_utf8(body.to_vec()).unwrap())
    }

    fn session() -> SessionIdentity {
        SessionIdentity {
            session_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
        }
    }

    fn key(company_id: Uuid) -> KeyIdentity {
        KeyIdentity {
            key_id: Uuid::now_v7(),
            company_id,
            permissions: BTreeSet::from(["ticket:create".to_string()]),
        }
    }

    #[tokio::test]
    async fn request_without_credentials_is_anonymous() {
        let (status, _, body) = call(app(Arc::default(), FakeCompanies::default()), &[]).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "Anonymous");
    }

    #[tokio::test]
    async fn valid_session_cookie_identifies_the_user() {
        let session = session();
        let authenticator = Arc::new(FakeAuthenticator {
            sessions: vec![("token".into(), session.clone())],
            ..Default::default()
        });

        let (status, _, body) = call(
            app(authenticator, FakeCompanies::default()),
            &[("cookie", "theme=dark; session=token")],
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            format!(
                "{:?}",
                Identity::User {
                    user_id: session.user_id,
                    session_id: session.session_id
                }
            )
        );
    }

    #[tokio::test]
    async fn valid_session_cookie_hands_the_current_session_to_the_handlers() {
        let session = session();
        let authenticator = Arc::new(FakeAuthenticator {
            sessions: vec![("token".into(), session.clone())],
            ..Default::default()
        });
        let app = Router::new()
            .route(
                "/session",
                get(|request: Request| async move {
                    request
                        .extensions()
                        .get::<auth::CurrentSession>()
                        .map(|current| current.id.to_string())
                        .unwrap_or_default()
                }),
            )
            .layer(axum::middleware::from_fn_with_state(
                AuthenticationState {
                    authenticator,
                    companies: Arc::new(FakeCompanies::default()),
                    expired_session_cookie: HeaderValue::from_static("session=; Max-Age=0"),
                },
                authenticate,
            ));
        let request = axum::http::Request::builder()
            .uri("/session")
            .header("cookie", "session=token")
            .body(Body::empty())
            .unwrap();

        let response = app.oneshot(request).await.unwrap();

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(body, session.session_id.to_string());
    }

    #[tokio::test]
    async fn invalid_session_cookie_answers_401_and_clears_it() {
        let (status, headers, _) = call(
            app(Arc::default(), FakeCompanies::default()),
            &[("cookie", "session=stale")],
        )
        .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(headers[SET_COOKIE], "session=; Max-Age=0");
    }

    #[tokio::test]
    async fn valid_key_identifies_the_integration_with_its_company_kind() {
        let company_id = Uuid::now_v7();
        let key = key(company_id);
        let authenticator = Arc::new(FakeAuthenticator {
            keys: vec![("abc.secret".into(), key.clone())],
            ..Default::default()
        });
        let companies = FakeCompanies {
            kinds: vec![(company_id, CompanyKind::GrainMerchant)],
            ..Default::default()
        };

        let (status, _, body) = call(
            app(authenticator, companies),
            &[("authorization", "Bearer abc.secret")],
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            format!(
                "{:?}",
                Identity::Integration {
                    key_id: key.key_id,
                    company_id,
                    permissions: key.permissions,
                    kind: CompanyKind::GrainMerchant
                }
            )
        );
    }

    #[tokio::test]
    async fn bearer_wins_over_the_cookie() {
        let company_id = Uuid::now_v7();
        let authenticator = Arc::new(FakeAuthenticator {
            keys: vec![("k".into(), key(company_id))],
            ..Default::default()
        });
        let companies = FakeCompanies {
            kinds: vec![(company_id, CompanyKind::Farm)],
            ..Default::default()
        };

        let (status, _, body) = call(
            app(authenticator.clone(), companies),
            &[("authorization", "Bearer k"), ("cookie", "session=stale")],
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(body.starts_with("Integration"));
        assert_eq!(
            *authenticator.seen.lock().unwrap(),
            vec!["key:k".to_string()]
        );
    }

    #[tokio::test]
    async fn unknown_key_answers_401() {
        let (status, headers, _) = call(
            app(Arc::default(), FakeCompanies::default()),
            &[("authorization", "Bearer nope")],
        )
        .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(headers.get(SET_COOKIE).is_none());
    }

    #[tokio::test]
    async fn key_of_a_removed_company_answers_401() {
        let authenticator = Arc::new(FakeAuthenticator {
            keys: vec![("k".into(), key(Uuid::now_v7()))],
            ..Default::default()
        });

        let (status, _, _) = call(
            app(authenticator, FakeCompanies::default()),
            &[("authorization", "Bearer k")],
        )
        .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn authorization_without_bearer_scheme_answers_401() {
        let (status, _, _) = call(
            app(Arc::default(), FakeCompanies::default()),
            &[("authorization", "Basic dXNlcjpwYXNz")],
        )
        .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn database_failure_answers_500() {
        let authenticator = Arc::new(FakeAuthenticator {
            fail: true,
            ..Default::default()
        });

        let (status, _, _) = call(
            app(authenticator, FakeCompanies::default()),
            &[("cookie", "session=token")],
        )
        .await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    }
}
