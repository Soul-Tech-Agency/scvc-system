//! QA [Backend] #79 B1: uniqueness and isolation around an optional document
//! (ADR 0026 D1, D3; spec AC-3), through the HTTP router and real Postgres.

use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{CompanyKind, Document};
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::employee_history::no_employees;
use crate::application::ports::fakes::fiscal_note_directory::no_notes;
use crate::application::usecases::fixtures::{
    CATALOG, ana, anonymous, bruno, company_owned_by, no_account_changes, nothing_open,
};
use crate::enterprise::entities::company::Company;
use crate::infra::database::testing::migrate;

type Who = (Uuid, Uuid);

async fn send(
    pool: &PgPool,
    (company, user): Who,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let extensions = request.extensions_mut();
    extensions.insert(Caller::new(None, CallerKind::User(user)));
    extensions.insert(Actor::user(None, user, company, true, BTreeSet::new()));
    let response = router(
        pool.clone(),
        CATALOG.into(),
        nothing_open(),
        no_account_changes(),
        no_employees(),
        no_notes(),
    )
    .oneshot(request)
    .await
    .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn two_companies(pool: &PgPool) -> (Who, Who) {
    migrate(pool).await;
    let (first, second) = (bruno(), ana());
    let users = PgUserRepository::new(pool.clone());
    for user in [&first, &second] {
        let action = ActionPerformed::new(&anonymous(), "test", "user", user.id());
        users.register(user, &action, &[]).await.unwrap();
    }
    let own = company_owned_by(first.id());
    let other = Company::new(
        "Outra",
        Document::new("11444777000161").unwrap(),
        CompanyKind::GrainMerchant,
        second.id(),
    )
    .unwrap();
    for company in [&own, &other] {
        let action = ActionPerformed::new(&anonymous(), "test", "company", company.id());
        PgCompanyRepository::new(pool.clone())
            .register(company, &action)
            .await
            .unwrap();
    }
    ((own.id(), first.id()), (other.id(), second.id()))
}

async fn post(pool: &PgPool, who: Who, body: Value) -> (StatusCode, Value) {
    send(pool, who, Method::POST, "/partners", Some(body)).await
}

async fn patch(pool: &PgPool, who: Who, id: &str, body: Value) -> (StatusCode, Value) {
    send(
        pool,
        who,
        Method::PATCH,
        &format!("/partners/{id}"),
        Some(body),
    )
    .await
}

fn id(body: &Value) -> String {
    body["data"]["id"].as_str().unwrap().to_string()
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or_default()
}

// The user's acceptance test, end to end: a partner registered with neither
// document nor phone is incomplete; filling both makes it complete, and the
// list filter follows.
#[sqlx::test(migrations = false)]
async fn the_user_flow_incomplete_then_completed(pool: PgPool) {
    let (own, _) = two_companies(&pool).await;

    let (status, created) = post(
        &pool,
        own,
        json!({"name": "Zé", "person_kind": "individual", "types": ["producer"]}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["data"]["incomplete"], true);
    let partner = id(&created);

    let (_, listed) = send(&pool, own, Method::GET, "/partners?incomplete=true", None).await;
    assert_eq!(listed["meta"]["total"], 1);

    let (status, filled) = patch(
        &pool,
        own,
        &partner,
        json!({"document": "529.982.247-25", "phone": "(14) 98888-7777"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{filled}");
    assert_eq!(filled["data"]["incomplete"], false);
    assert_eq!(filled["data"]["missing_fields"], json!([]));

    let (_, listed) = send(&pool, own, Method::GET, "/partners?incomplete=true", None).await;
    assert_eq!(listed["meta"]["total"], 0);
    let (_, listed) = send(&pool, own, Method::GET, "/partners?incomplete=false", None).await;
    assert_eq!(listed["meta"]["total"], 1);
}

// Filling a document already used by another partner of the company is a 409
// on PATCH too, and nothing is written.
#[sqlx::test(migrations = false)]
async fn filling_a_document_in_use_is_a_conflict_and_changes_nothing(pool: PgPool) {
    let (own, _) = two_companies(&pool).await;
    post(
        &pool,
        own,
        json!({"name": "Dono", "document": "11.222.333/0001-81", "types": ["customer"]}),
    )
    .await;
    let (_, created) = post(
        &pool,
        own,
        json!({"name": "Sem Doc", "person_kind": "company", "types": ["customer"]}),
    )
    .await;
    let partner = id(&created);

    let (status, body) = patch(&pool, own, &partner, json!({"document": "11222333000181"})).await;

    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(code(&body), "partner_document_in_use");
    let (_, read) = send(
        &pool,
        own,
        Method::GET,
        &format!("/partners/{partner}"),
        None,
    )
    .await;
    assert!(read["data"]["document"].is_null());
    assert_eq!(read["data"]["incomplete"], true);
}

// Clearing a document frees it: another partner may take it, and the first
// one then cannot take it back (still unique among active partners).
#[sqlx::test(migrations = false)]
async fn a_cleared_document_is_free_for_another_partner_and_stays_unique(pool: PgPool) {
    let (own, _) = two_companies(&pool).await;
    let (_, first) = post(
        &pool,
        own,
        json!({"name": "Primeiro", "document": "52998224725", "types": ["producer"]}),
    )
    .await;
    let first = id(&first);

    let (status, _) = patch(&pool, own, &first, json!({"document": null})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, second) = post(
        &pool,
        own,
        json!({"name": "Segundo", "document": "529.982.247-25", "types": ["producer"]}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{second}");

    let (status, body) = patch(&pool, own, &first, json!({"document": "52998224725"})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(code(&body), "partner_document_in_use");
}

// The same CNPJ in another company is not a duplicate; a partner without a
// document of another company is neither listed nor counted nor readable.
#[sqlx::test(migrations = false)]
async fn documents_and_incomplete_partners_stay_inside_their_company(pool: PgPool) {
    let (own, other) = two_companies(&pool).await;
    let body = json!({"name": "Mesmo", "document": "11222333000181", "types": ["customer"]});
    assert_eq!(post(&pool, own, body.clone()).await.0, StatusCode::CREATED);
    assert_eq!(post(&pool, other, body).await.0, StatusCode::CREATED);
    let (_, hidden) = post(
        &pool,
        other,
        json!({"name": "Fora", "person_kind": "individual", "types": ["producer"]}),
    )
    .await;

    let (_, listed) = send(&pool, own, Method::GET, "/partners?incomplete=true", None).await;
    assert_eq!(listed["meta"]["total"], 1);
    assert!(
        listed["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["name"] != "Fora")
    );
    let (status, _) = send(
        &pool,
        own,
        Method::GET,
        &format!("/partners/{}", id(&hidden)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = patch(&pool, own, &id(&hidden), json!({"name": "Invadido"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// `person_kind` on PATCH: changes the kind of a partner without a document;
// `null` is treated as absent (keeps the kind); and clearing the document
// together with a new kind applies both.
#[sqlx::test(migrations = false)]
async fn patch_person_kind_without_a_document(pool: PgPool) {
    let (own, _) = two_companies(&pool).await;
    let (_, created) = post(
        &pool,
        own,
        json!({"name": "A", "person_kind": "individual", "types": ["producer"]}),
    )
    .await;
    let partner = id(&created);

    let (status, body) = patch(&pool, own, &partner, json!({"person_kind": "company"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["person_kind"], "company");

    let (status, body) = patch(&pool, own, &partner, json!({"person_kind": null})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["person_kind"], "company");

    let (_, with) = post(
        &pool,
        own,
        json!({"name": "B", "document": "52998224725", "types": ["producer"]}),
    )
    .await;
    let (status, body) = patch(
        &pool,
        own,
        &id(&with),
        json!({"document": null, "person_kind": "company"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["document"].is_null());
    assert_eq!(body["data"]["person_kind"], "company");

    let stored: (Option<String>, Option<String>) =
        sqlx::query_as("SELECT document, person_kind FROM party.partners WHERE id = $1::uuid")
            .bind(id(&with))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, (None, Some("company".to_string())));
}

// Two concurrent registrations of the same CNPJ: exactly one is created, the
// other is a 409 (never a 500, never two rows).
#[sqlx::test(migrations = false)]
async fn concurrent_registrations_of_one_document_create_one_partner(pool: PgPool) {
    let (own, _) = two_companies(&pool).await;
    let body = json!({"name": "Corrida", "document": "11222333000181", "types": ["customer"]});

    let (first, second) = tokio::join!(
        post(&pool, own, body.clone()),
        post(&pool, own, body.clone())
    );

    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::CREATED, StatusCode::CONFLICT],
        "{first:?} {second:?}"
    );
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM party.partners WHERE document = '11222333000181' AND deleted_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 1);
}

// The party person kind must not take the schema name `PersonKindData`, which
// the tasks API already uses (member|employee): both would merge into one
// component of the app's OpenAPI and document the tasks fields wrongly.
#[test]
fn the_partner_person_kind_schema_does_not_take_the_tasks_name() {
    use utoipa::OpenApi;

    let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let schemas = &spec["components"]["schemas"];

    assert!(
        schemas.get("PersonKindData").is_none(),
        "{}",
        schemas["PersonKindData"]
    );
    assert_eq!(
        schemas["PartnerPersonKindData"]["enum"],
        json!(["individual", "company"])
    );
}
