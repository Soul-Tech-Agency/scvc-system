use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::header::{CONTENT_TYPE, SET_COOKIE};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use serde_json::{Value, json};
use shared_kernel::events::{Event, InboxEntry, LoginCodeRequested, UserPurgeConfirmed};
use shared_kernel::http::ActiveCompanyKind;
use shared_kernel::value_objects::{Channel, CompanyKind, PermissionKinds};
use shared_kernel::{Actor, Caller, CallerKind};
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

use super::extensions::{ClientInfo, CurrentSession};
use super::{ApiDoc, UseCases, routes};
use crate::application::config::AuthConfig;
use crate::application::ports::fakes::user_directory::FakeUserDirectory;
use crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository;
use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
use crate::application::secrets::hash_secret;
use crate::application::usecases::login_code::send_user_purge_code::{
    SendUserPurgeCodeRequest, SendUserPurgeCodeUseCase,
};

const CATALOG: &[&str] = &[
    "ticket:create",
    "integration_key:create",
    "integration_key:read",
];

struct Setup {
    users: Arc<FakeUserDirectory>,
    codes: Arc<FakeLoginCodeRepository>,
    sessions: Arc<FakeSessionRepository>,
    keys: Arc<FakeIntegrationKeyRepository>,
}

impl Setup {
    fn new() -> Self {
        let codes = Arc::new(FakeLoginCodeRepository::default());
        Self {
            users: Arc::new(FakeUserDirectory::default()),
            sessions: Arc::new(FakeSessionRepository::new(codes.clone())),
            codes,
            keys: Arc::new(FakeIntegrationKeyRepository::default()),
        }
    }

    async fn send(&self, request: Request<Body>) -> Response {
        routes(UseCases::with(
            self.users.clone(),
            self.codes.clone(),
            self.sessions.clone(),
            self.keys.clone(),
            CATALOG.into(),
            PermissionKinds::new(
                CATALOG
                    .iter()
                    .map(|value| (*value, &[CompanyKind::Farm, CompanyKind::GrainMerchant][..])),
            ),
            AuthConfig::new(vec![9; 32], false).unwrap(),
        ))
        .oneshot(request)
        .await
        .unwrap()
    }

    fn last_code(&self) -> String {
        self.codes
            .events
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|event| event.event_type == "LoginCodeRequested")
            .map(|event| event.decode::<LoginCodeRequested>().unwrap().code)
            .unwrap()
    }
}

fn anonymous() -> Caller {
    Caller::new(None, CallerKind::Anonymous)
}

fn json_request(method: &str, uri: &str, body: Value, caller: Caller) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    request.extensions_mut().insert(caller);
    request
}

fn empty_request(method: &str, uri: &str, caller: Caller) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    request.extensions_mut().insert(caller);
    request
}

async fn body(response: Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    }
}

fn cookie(response: &Response) -> Option<String> {
    response
        .headers()
        .get(SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_string())
}

#[tokio::test]
async fn codes_answer_202_with_no_body_whether_the_contact_exists_or_not() {
    let setup = Setup::new();
    setup.users.add("ana@example.com", "+5514999999999", true);

    let known = setup
        .send(json_request(
            "POST",
            "/auth/codes",
            json!({ "contact": "ana@example.com" }),
            anonymous(),
        ))
        .await;
    let unknown = setup
        .send(json_request(
            "POST",
            "/auth/codes",
            json!({ "contact": "ghost@example.com" }),
            anonymous(),
        ))
        .await;

    assert_eq!(known.status(), StatusCode::ACCEPTED);
    assert_eq!(unknown.status(), StatusCode::ACCEPTED);
    assert_eq!(body(known).await, body(unknown).await);
}

#[tokio::test]
async fn a_malformed_body_is_a_bad_request() {
    let setup = Setup::new();

    let response = setup
        .send(json_request(
            "POST",
            "/auth/codes",
            json!({ "email": "x" }),
            anonymous(),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn login_sets_the_session_cookie_and_never_returns_the_token() {
    let setup = Setup::new();
    setup.users.add("ana@example.com", "+5514999999999", true);
    setup
        .send(json_request(
            "POST",
            "/auth/codes",
            json!({ "contact": "ana@example.com" }),
            anonymous(),
        ))
        .await;
    let mut request = json_request(
        "POST",
        "/auth/sessions",
        json!({ "contact": "ana@example.com", "code": setup.last_code() }),
        anonymous(),
    );
    request.extensions_mut().insert(ClientInfo {
        ip: Some("10.0.0.1".into()),
        user_agent: Some("Mozilla/5.0".into()),
    });

    let response = setup.send(request).await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let set_cookie = cookie(&response).unwrap();
    let token = set_cookie
        .strip_prefix("session=")
        .and_then(|rest| rest.split(';').next())
        .unwrap()
        .to_string();
    assert!(set_cookie.ends_with("; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=2592000"));
    assert_eq!(setup.sessions.all()[0].token_hash(), hash_secret(&token));
    let json = body(response).await;
    assert!(!json.to_string().contains(&token));
    assert_eq!(json["data"]["current"], json!(true));
    assert_eq!(json["data"]["ip"], json!("10.0.0.1"));
}

#[tokio::test]
async fn a_wrong_code_answers_invalid_code() {
    let setup = Setup::new();

    let response = setup
        .send(json_request(
            "POST",
            "/auth/sessions",
            json!({ "contact": "ghost@example.com", "code": "123456" }),
            anonymous(),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(cookie(&response).is_none());
    assert_eq!(body(response).await["error"]["code"], json!("invalid_code"));
}

fn stored_session(setup: &Setup, user_id: Uuid) -> Uuid {
    let session = crate::enterprise::entities::session::Session::new(
        user_id,
        Uuid::now_v7().to_string(),
        None,
        None,
        chrono::Utc::now(),
    )
    .unwrap();
    let id = session.id();
    setup.sessions.insert(session);
    id
}

#[tokio::test]
async fn logout_ends_the_current_session_and_clears_the_cookie() {
    let setup = Setup::new();
    let user_id = Uuid::now_v7();
    let id = stored_session(&setup, user_id);
    let mut request = empty_request(
        "DELETE",
        "/auth/sessions/current",
        Caller::new(None, CallerKind::User(user_id)),
    );
    request.extensions_mut().insert(CurrentSession { id });

    let response = setup.send(request).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        cookie(&response).as_deref(),
        Some("session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0")
    );
    assert!(setup.sessions.all()[0].ended_at().is_some());
}

#[tokio::test]
async fn logout_without_a_session_cookie_is_unauthenticated() {
    let setup = Setup::new();

    let response = setup
        .send(empty_request(
            "DELETE",
            "/auth/sessions/current",
            Caller::new(None, CallerKind::User(Uuid::now_v7())),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn ending_another_session_keeps_the_cookie() {
    let setup = Setup::new();
    let user_id = Uuid::now_v7();
    let current = stored_session(&setup, user_id);
    let other = stored_session(&setup, user_id);
    let mut request = empty_request(
        "DELETE",
        &format!("/auth/sessions/{other}"),
        Caller::new(None, CallerKind::User(user_id)),
    );
    request
        .extensions_mut()
        .insert(CurrentSession { id: current });

    let response = setup.send(request).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(cookie(&response).is_none());
    assert_eq!(body(response).await["data"]["current"], json!(false));
}

#[tokio::test]
async fn ending_the_current_session_by_id_clears_the_cookie() {
    let setup = Setup::new();
    let user_id = Uuid::now_v7();
    let current = stored_session(&setup, user_id);
    let mut request = empty_request(
        "DELETE",
        &format!("/auth/sessions/{current}"),
        Caller::new(None, CallerKind::User(user_id)),
    );
    request
        .extensions_mut()
        .insert(CurrentSession { id: current });

    let response = setup.send(request).await;

    assert!(cookie(&response).is_some());
}

#[tokio::test]
async fn ending_all_sessions_clears_the_cookie_and_counts_them() {
    let setup = Setup::new();
    let user_id = Uuid::now_v7();
    stored_session(&setup, user_id);
    stored_session(&setup, user_id);

    let response = setup
        .send(empty_request(
            "DELETE",
            "/auth/sessions",
            Caller::new(None, CallerKind::User(user_id)),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(cookie(&response).is_some());
    assert_eq!(body(response).await, json!({ "data": { "ended": 2 } }));
}

#[tokio::test]
async fn lists_sessions_marking_the_current_one() {
    let setup = Setup::new();
    let user_id = Uuid::now_v7();
    let current = stored_session(&setup, user_id);
    let mut request = empty_request(
        "GET",
        "/auth/sessions?page=1&per_page=10",
        Caller::new(None, CallerKind::User(user_id)),
    );
    request
        .extensions_mut()
        .insert(CurrentSession { id: current });

    let response = setup.send(request).await;

    assert_eq!(response.status(), StatusCode::OK);
    let json = body(response).await;
    assert_eq!(json["data"][0]["id"], json!(current));
    assert_eq!(json["data"][0]["current"], json!(true));
    assert!(json["data"][0].get("token_hash").is_none());
    assert_eq!(
        json["meta"],
        json!({ "page": 1, "per_page": 10, "total": 1 })
    );
}

fn with_actor(mut request: Request<Body>, actor: Actor) -> Request<Body> {
    request.extensions_mut().insert(actor);
    request
        .extensions_mut()
        .insert(ActiveCompanyKind(CompanyKind::GrainMerchant));
    request
}

#[tokio::test]
async fn creates_an_integration_key_and_shows_it_once() {
    let setup = Setup::new();
    let company_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    let actor = Actor::user(None, user_id, company_id, true, BTreeSet::new());

    let response = setup
        .send(with_actor(
            json_request(
                "POST",
                "/integration-keys",
                json!({ "name": "Balança", "permissions": ["ticket:create"] }),
                Caller::new(None, CallerKind::User(user_id)),
            ),
            actor.clone(),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let json = body(response).await;
    let key = json["key"].as_str().unwrap();
    assert!(key.starts_with(json["data"]["id"].as_str().unwrap()));
    assert!(json["data"].get("secret_hash").is_none());

    let listed = setup
        .send(with_actor(
            empty_request(
                "GET",
                "/integration-keys",
                Caller::new(None, CallerKind::User(user_id)),
            ),
            actor,
        ))
        .await;
    let listed = body(listed).await;
    assert_eq!(listed["meta"]["total"], json!(1));
    assert!(!listed.to_string().contains(key.split_once('.').unwrap().1));
}

#[tokio::test]
async fn integration_key_routes_need_an_active_company() {
    let setup = Setup::new();

    let response = setup
        .send(empty_request(
            "GET",
            "/integration-keys",
            Caller::new(None, CallerKind::User(Uuid::now_v7())),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body(response).await["error"]["code"],
        json!("company_required")
    );
}

impl Setup {
    async fn send_user_purge_code(&self, user_id: Uuid, purge_request_id: Uuid) -> String {
        SendUserPurgeCodeUseCase::new(
            self.codes.clone(),
            AuthConfig::new(vec![9; 32], false).unwrap(),
        )
        .handle(
            &Caller::system(None),
            SendUserPurgeCodeRequest {
                purge_request_id,
                user_id,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "auth.UserPurgeRequested",
                },
            },
        )
        .await
        .unwrap();
        self.last_code()
    }
}

#[tokio::test]
async fn confirming_a_user_purge_answers_200_with_the_request() {
    let setup = Setup::new();
    let user_id = Uuid::now_v7();
    let purge_request_id = Uuid::now_v7();
    let code = setup.send_user_purge_code(user_id, purge_request_id).await;

    let response = setup
        .send(json_request(
            "POST",
            "/auth/user-purge-confirmations",
            json!({ "purge_request_id": purge_request_id, "code": code }),
            Caller::new(None, CallerKind::User(user_id)),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(cookie(&response).is_none());
    let body = body(response).await;
    assert_eq!(body["data"]["purge_request_id"], json!(purge_request_id));
    assert!(body["data"]["confirmed_at"].is_string());
    assert!(!body.to_string().contains(&code));
    let confirmed = setup
        .codes
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|event| event.event_type == UserPurgeConfirmed::TYPE);
    assert!(confirmed);
}

#[tokio::test]
async fn confirming_a_user_purge_with_a_wrong_code_answers_invalid_code() {
    let setup = Setup::new();
    let user_id = Uuid::now_v7();
    let purge_request_id = Uuid::now_v7();
    let code = setup.send_user_purge_code(user_id, purge_request_id).await;
    let wrong = if code == "000000" { "111111" } else { "000000" };

    let response = setup
        .send(json_request(
            "POST",
            "/auth/user-purge-confirmations",
            json!({ "purge_request_id": purge_request_id, "code": wrong }),
            Caller::new(None, CallerKind::User(user_id)),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body(response).await["error"]["code"], json!("invalid_code"));
}

#[tokio::test]
async fn confirming_a_user_purge_needs_a_session() {
    let setup = Setup::new();

    let response = setup
        .send(json_request(
            "POST",
            "/auth/user-purge-confirmations",
            json!({ "purge_request_id": Uuid::now_v7(), "code": "123456" }),
            anonymous(),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_user_purge_code_never_opens_a_session() {
    let setup = Setup::new();
    let user = setup.users.add("ana@example.com", "+5514999999999", true);
    let code = setup.send_user_purge_code(user.id, Uuid::now_v7()).await;

    let response = setup
        .send(json_request(
            "POST",
            "/auth/sessions",
            json!({ "contact": "ana@example.com", "code": code }),
            anonymous(),
        ))
        .await;

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(cookie(&response).is_none());
}

#[test]
fn api_doc_lists_every_route() {
    let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let paths = doc["paths"].as_object().unwrap();

    for path in [
        "/auth/codes",
        "/auth/sessions",
        "/auth/sessions/current",
        "/auth/sessions/{id}",
        "/auth/user-purge-confirmations",
        "/integration-keys",
        "/integration-keys/{id}",
    ] {
        assert!(paths.contains_key(path), "{path}");
    }
    assert!(doc["components"]["schemas"].get("ErrorBody").is_some());
    assert!(doc["components"]["schemas"].get("PageMeta").is_some());
}
