use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use shared_kernel::value_objects::{Channel, CompanyKind, PermissionKinds};
use shared_kernel::{Actor, Caller, CallerKind};
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

use super::{ApiDoc, Repositories, UseCases, routes};
use crate::application::ports::fakes::FakeStockDirectory;
use crate::application::repositories::fakes::FakeParty;
use crate::enterprise::entities::company::tests::company;
use crate::enterprise::entities::user::tests::user;
use crate::enterprise::entities::user_purge_request::tests::scheduled;
use crate::enterprise::entities::{User, UserPurgeRequest};
use crate::enterprise::value_objects::UserPurgeStatus;

async fn send(fake: &Arc<FakeParty>, request: Request<Body>) -> Response {
    routes(UseCases::with(
        Repositories {
            users: fake.clone(),
            companies: fake.clone(),
            members: fake.clone(),
            partners: fake.clone(),
            purge_requests: fake.clone(),
        },
        crate::PERMISSIONS.into(),
        PermissionKinds::new([]),
        FakeStockDirectory::new(),
    ))
    .oneshot(request)
    .await
    .unwrap()
}

fn caller(user_id: Uuid) -> Caller {
    Caller::new(None, CallerKind::User(user_id))
}

fn request(method: &str, uri: &str, body: Option<Value>, caller: Caller) -> Request<Body> {
    let builder = Request::builder().method(method).uri(uri);
    let mut request = match body {
        Some(body) => builder
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    request.extensions_mut().insert(caller);
    request
}

async fn body(response: Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn with_user() -> (Arc<FakeParty>, User) {
    let fake = FakeParty::new();
    let user = user();
    fake.add_user(user.clone());
    (fake, user)
}

#[tokio::test]
async fn requesting_the_purge_answers_202_with_the_request_awaiting_the_code() {
    let (fake, user) = with_user();

    let response = send(
        &fake,
        request(
            "POST",
            "/me/purge",
            Some(json!({ "channel": "whatsapp" })),
            caller(user.id()),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let body = body(response).await;
    assert_eq!(body["data"]["status"], json!("awaiting_code"));
    assert_eq!(body["data"]["channel"], json!("whatsapp"));
    assert_eq!(body["data"]["purge_at"], Value::Null);
    let id: Uuid = serde_json::from_value(body["data"]["id"].clone()).unwrap();
    assert!(fake.purge_request(id).is_some());
    assert!(fake.user(user.id()).is_some());
}

#[tokio::test]
async fn requesting_the_purge_as_sole_owner_answers_sole_owner() {
    let (fake, user) = with_user();
    fake.add_company(company(user.id()));

    let response = send(
        &fake,
        request(
            "POST",
            "/me/purge",
            Some(json!({ "channel": "email" })),
            caller(user.id()),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body(response).await["error"]["code"], json!("sole_owner"));
}

#[tokio::test]
async fn requesting_the_purge_again_once_scheduled_answers_purge_already_scheduled() {
    let (fake, user) = with_user();
    fake.add_purge_request(scheduled(user.id(), Utc::now() + Duration::hours(3)));

    let response = send(
        &fake,
        request(
            "POST",
            "/me/purge",
            Some(json!({ "channel": "email" })),
            caller(user.id()),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = body(response).await;
    assert_eq!(body["error"]["code"], json!("purge_already_scheduled"));
    assert_eq!(
        body["error"]["message"],
        json!("Sua conta já está marcada para ser apagada.")
    );
}

#[tokio::test]
async fn requesting_the_purge_needs_a_session() {
    let (fake, _) = with_user();

    let response = send(
        &fake,
        request(
            "POST",
            "/me/purge",
            Some(json!({ "channel": "email" })),
            Caller::new(None, CallerKind::Anonymous),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn canceling_the_purge_answers_the_canceled_request() {
    let (fake, user) = with_user();
    let purge_request = scheduled(user.id(), Utc::now() + Duration::hours(3));
    fake.add_purge_request(purge_request.clone());

    let response = send(
        &fake,
        request("POST", "/me/purge/cancel", None, caller(user.id())),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = body(response).await;
    assert_eq!(body["data"]["id"], json!(purge_request.id()));
    assert_eq!(body["data"]["status"], json!("canceled"));
    assert_eq!(
        fake.purge_request(purge_request.id()).unwrap().status(),
        UserPurgeStatus::Canceled
    );
}

#[tokio::test]
async fn canceling_without_an_open_request_answers_not_found() {
    let (fake, user) = with_user();

    let response = send(
        &fake,
        request("POST", "/me/purge/cancel", None, caller(user.id())),
    )
    .await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn me_shows_the_scheduled_purge() {
    let (fake, user) = with_user();
    let purge_request = scheduled(user.id(), Utc::now() + Duration::hours(3));
    fake.add_purge_request(purge_request.clone());

    let response = send(&fake, request("GET", "/me", None, caller(user.id()))).await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = body(response).await;
    assert_eq!(body["data"]["id"], json!(user.id()));
    assert_eq!(body["data"]["email"], json!(user.email().as_str()));
    assert_eq!(
        body["data"]["purge_request"]["id"],
        json!(purge_request.id())
    );
    assert_eq!(body["data"]["purge_request"]["status"], json!("scheduled"));
    assert_eq!(
        body["data"]["purge_request"]["purge_at"],
        json!(purge_request.purge_at())
    );
}

#[tokio::test]
async fn me_has_no_purge_request_while_awaiting_the_code() {
    let (fake, user) = with_user();
    fake.add_purge_request(UserPurgeRequest::new(user.id(), Channel::Email));

    let response = send(&fake, request("GET", "/me", None, caller(user.id()))).await;

    assert_eq!(body(response).await["data"]["purge_request"], Value::Null);
}

#[test]
fn api_doc_lists_the_purge_routes() {
    let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let paths = doc["paths"].as_object().unwrap();

    for path in ["/me", "/me/purge", "/me/purge/cancel"] {
        assert!(paths.contains_key(path), "{path}");
    }
    assert!(doc["paths"]["/me/purge"]["post"]["responses"]["202"].is_object());
}

async fn send_as(fake: &Arc<FakeParty>, actor: Actor) -> Response {
    let kinds = PermissionKinds::new(
        crate::PERMISSIONS
            .iter()
            .map(|value| (*value, &[CompanyKind::Farm, CompanyKind::GrainMerchant][..])),
    );
    let mut request = request("GET", "/me/membership", None, actor.caller().clone());
    request.extensions_mut().insert(actor);
    routes(UseCases::with(
        Repositories {
            users: fake.clone(),
            companies: fake.clone(),
            members: fake.clone(),
            partners: fake.clone(),
            purge_requests: fake.clone(),
        },
        crate::PERMISSIONS.into(),
        kinds,
        FakeStockDirectory::new(),
    ))
    .oneshot(request)
    .await
    .unwrap()
}

#[tokio::test]
async fn me_membership_answers_the_role_the_effective_permissions_and_the_kind() {
    let (fake, user) = with_user();
    let company = company(user.id());
    fake.add_company(company.clone());

    let response = send_as(
        &fake,
        Actor::user(None, user.id(), company.id(), true, BTreeSet::new()),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers().get(CACHE_CONTROL).unwrap(), "no-store");
    let body = body(response).await;
    let mut expected: Vec<&str> = crate::PERMISSIONS.to_vec();
    expected.sort();
    assert_eq!(
        body,
        json!({
            "data": {
                "company_id": company.id(),
                "company_name": "Fazenda Boa Vista",
                "company_kind": "farm",
                "role": "owner",
                "permissions": expected,
            }
        })
    );
}

#[tokio::test]
async fn me_membership_refuses_an_integration_key() {
    let (fake, user) = with_user();
    let company = company(user.id());
    fake.add_company(company.clone());

    let response = send_as(
        &fake,
        Actor::integration(
            None,
            Uuid::now_v7(),
            company.id(),
            BTreeSet::from(["member:read".to_string()]),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn me_membership_needs_an_active_company() {
    let (fake, user) = with_user();

    let response = send(
        &fake,
        request("GET", "/me/membership", None, caller(user.id())),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[test]
fn api_doc_lists_the_own_membership() {
    let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();

    assert!(doc["paths"]["/me/membership"]["get"]["responses"]["200"].is_object());
    assert!(doc["components"]["schemas"]["OwnMembershipData"].is_object());
}
