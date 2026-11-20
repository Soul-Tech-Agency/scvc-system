use std::sync::Arc;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
use uuid::Uuid;

use super::authentication::Identity;
use super::request_id::RequestId;
use super::{ActiveCompanyKind, CompanyAccess};

pub const COMPANY_HEADER: &str = "x-company-id";

pub async fn resolve(
    State(companies): State<Arc<dyn CompanyAccess>>,
    mut request: Request,
    next: Next,
) -> Response {
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .map(|RequestId(id)| *id);
    let identity = request
        .extensions()
        .get::<Identity>()
        .cloned()
        .unwrap_or(Identity::Anonymous);

    let (caller, active) = match identity {
        Identity::Anonymous => (Caller::new(request_id, CallerKind::Anonymous), None),
        Identity::Integration {
            key_id,
            company_id,
            permissions,
            kind,
        } => {
            let actor = Actor::integration(request_id, key_id, company_id, permissions);
            (actor.caller().clone(), Some((actor, kind)))
        }
        Identity::User { user_id, .. } => {
            let caller = Caller::new(request_id, CallerKind::User(user_id));
            match request.headers().get(COMPANY_HEADER) {
                None => (caller, None),
                Some(value) => {
                    let Some(company_id) = value
                        .to_str()
                        .ok()
                        .and_then(|text| Uuid::parse_str(text.trim()).ok())
                    else {
                        return with_caller(super::bad_request(), &caller, None);
                    };
                    let membership = match companies.membership(company_id, user_id).await {
                        Ok(membership) => membership,
                        Err(error) => return with_caller(super::internal(error), &caller, None),
                    };
                    let Some(membership) = membership else {
                        return with_caller(
                            UseCaseError::Forbidden("member").into_response(),
                            &caller,
                            None,
                        );
                    };
                    let actor = Actor::user(
                        request_id,
                        user_id,
                        company_id,
                        membership.owner,
                        membership.permissions,
                    );
                    (caller, Some((actor, membership.kind)))
                }
            }
        }
    };

    request.extensions_mut().insert(caller.clone());
    let actor = active.map(|(actor, kind)| {
        request.extensions_mut().insert(actor.clone());
        request.extensions_mut().insert(ActiveCompanyKind(kind));
        actor
    });
    let response = next.run(request).await;
    with_caller(response, &caller, actor)
}

fn with_caller(mut response: Response, caller: &Caller, actor: Option<Actor>) -> Response {
    response.extensions_mut().insert(caller.clone());
    if let Some(actor) = actor {
        response.extensions_mut().insert(actor);
    }
    response
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::Router;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::get;
    use shared_kernel::value_objects::CompanyKind;
    use tower::ServiceExt;

    use super::*;
    use crate::middleware::MemberAccess;
    use crate::middleware::authentication::tests::FakeCompanies;

    async fn probe(request: Request) -> String {
        let caller = request.extensions().get::<Caller>().unwrap();
        let actor = request.extensions().get::<Actor>();
        let kind = request.extensions().get::<ActiveCompanyKind>();
        format!(
            "{:?}|{:?}|{:?}",
            caller.kind(),
            actor.map(|a| (a.company_id(), a.is_owner(), a.has("partner:read"))),
            kind.map(|k| k.0)
        )
    }

    async fn call(
        identity: Identity,
        companies: FakeCompanies,
        company_header: Option<&str>,
    ) -> (StatusCode, Option<Caller>, Option<Actor>, String) {
        let request_id = Uuid::now_v7();
        let app = Router::new()
            .route("/probe", get(probe))
            .layer(axum::middleware::from_fn_with_state(
                Arc::new(companies) as Arc<dyn CompanyAccess>,
                resolve,
            ))
            .layer(axum::Extension(identity))
            .layer(axum::Extension(RequestId(request_id)));
        let mut builder = axum::http::Request::builder().uri("/probe");
        if let Some(header) = company_header {
            builder = builder.header(COMPANY_HEADER, header);
        }
        let response = app
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let caller = response.extensions().get::<Caller>().cloned();
        let actor = response.extensions().get::<Actor>().cloned();
        if let Some(caller) = &caller {
            assert_eq!(caller.request_id(), Some(request_id));
        }
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            caller,
            actor,
            String::from_utf8(body.to_vec()).unwrap(),
        )
    }

    fn user(user_id: Uuid) -> Identity {
        Identity::User {
            user_id,
            session_id: Uuid::now_v7(),
        }
    }

    #[tokio::test]
    async fn anonymous_gets_an_anonymous_caller_and_no_actor() {
        let (status, caller, actor, _) = call(
            Identity::Anonymous,
            FakeCompanies::default(),
            Some(&Uuid::now_v7().to_string()),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(caller.map(|c| *c.kind()), Some(CallerKind::Anonymous));
        assert!(actor.is_none());
    }

    #[tokio::test]
    async fn user_without_company_header_gets_only_a_caller() {
        let user_id = Uuid::now_v7();

        let (status, caller, actor, body) =
            call(user(user_id), FakeCompanies::default(), None).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(caller.map(|c| *c.kind()), Some(CallerKind::User(user_id)));
        assert!(actor.is_none());
        assert!(body.ends_with("|None|None"));
    }

    #[tokio::test]
    async fn member_gets_an_actor_with_role_permissions_and_kind() {
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let companies = FakeCompanies {
            members: vec![(
                company_id,
                user_id,
                MemberAccess {
                    owner: false,
                    permissions: BTreeSet::from(["partner:read".to_string()]),
                    kind: CompanyKind::GrainMerchant,
                },
            )],
            ..Default::default()
        };

        let (status, _, actor, body) =
            call(user(user_id), companies, Some(&company_id.to_string())).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(actor.map(|a| a.company_id()), Some(company_id));
        assert_eq!(
            body,
            format!("User({user_id:?})|Some(({company_id:?}, false, true))|Some(GrainMerchant)")
        );
    }

    #[tokio::test]
    async fn non_member_gets_403() {
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let companies = FakeCompanies {
            members: vec![(
                company_id,
                Uuid::now_v7(),
                MemberAccess {
                    owner: true,
                    permissions: BTreeSet::new(),
                    kind: CompanyKind::Farm,
                },
            )],
            ..Default::default()
        };

        let (status, caller, actor, _) =
            call(user(user_id), companies, Some(&company_id.to_string())).await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(caller.map(|c| *c.kind()), Some(CallerKind::User(user_id)));
        assert!(actor.is_none());
    }

    #[tokio::test]
    async fn company_header_that_is_not_a_uuid_gets_400() {
        let (status, _, _, body) =
            call(user(Uuid::now_v7()), FakeCompanies::default(), Some("acme")).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("bad_request"));
    }

    #[tokio::test]
    async fn membership_failure_gets_500() {
        let companies = FakeCompanies {
            fail: true,
            ..Default::default()
        };

        let (status, _, _, _) = call(
            user(Uuid::now_v7()),
            companies,
            Some(&Uuid::now_v7().to_string()),
        )
        .await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn integration_gets_its_key_company_and_ignores_the_header() {
        let key_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let identity = Identity::Integration {
            key_id,
            company_id,
            permissions: BTreeSet::from(["partner:read".to_string()]),
            kind: CompanyKind::Farm,
        };

        let (status, caller, actor, body) = call(
            identity,
            FakeCompanies::default(),
            Some(&Uuid::now_v7().to_string()),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            caller.map(|c| *c.kind()),
            Some(CallerKind::Integration(key_id))
        );
        assert_eq!(actor.map(|a| a.company_id()), Some(company_id));
        assert!(body.ends_with(&format!("Some(({company_id:?}, false, true))|Some(Farm)")));
    }
}
