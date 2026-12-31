use std::collections::BTreeSet;
use std::sync::Arc;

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
    CATALOG, ana, anonymous, bruno, company_owned_by, jose, no_account_changes, nothing_open,
};
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::user::User;
use crate::infra::database::testing::migrate;

fn catalog() -> Arc<[&'static str]> {
    CATALOG
        .iter()
        .chain(&["camera:read", "camera:watch"])
        .copied()
        .collect()
}

async fn send(
    pool: &PgPool,
    user_id: Uuid,
    actor: Option<Actor>,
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
    extensions.insert(Caller::new(None, CallerKind::User(user_id)));
    if let Some(actor) = actor {
        extensions.insert(actor);
    }
    let response = router(
        pool.clone(),
        catalog(),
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

fn owner(user_id: Uuid, company_id: Uuid) -> Option<Actor> {
    Some(Actor::user(
        None,
        user_id,
        company_id,
        true,
        BTreeSet::new(),
    ))
}

fn member(user_id: Uuid, company_id: Uuid, granted: &[&str]) -> Option<Actor> {
    Some(Actor::user(
        None,
        user_id,
        company_id,
        false,
        granted.iter().map(|code| code.to_string()).collect(),
    ))
}

async fn register_user(pool: &PgPool, user: &User) {
    let action = ActionPerformed::new(&anonymous(), "test", "user", user.id());
    PgUserRepository::new(pool.clone())
        .register(user, &action, &[])
        .await
        .unwrap();
}

async fn register_company(pool: &PgPool, company: &Company) {
    let action = ActionPerformed::new(&anonymous(), "test", "company", company.id());
    PgCompanyRepository::new(pool.clone())
        .register(company, &action)
        .await
        .unwrap();
}

async fn seed(pool: &PgPool) -> (User, User, Company) {
    let (owner, ana) = (bruno(), ana());
    register_user(pool, &owner).await;
    register_user(pool, &ana).await;
    let company = company_owned_by(owner.id());
    register_company(pool, &company).await;
    (owner, ana, company)
}

async fn add_member(pool: &PgPool, owner_id: Uuid, company_id: Uuid, granted: Value) -> Value {
    let (status, body) = send(
        pool,
        owner_id,
        owner(owner_id, company_id),
        Method::POST,
        "/members",
        Some(json!({ "contact": "ana@example.com", "role": "restricted", "permissions": granted })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

#[sqlx::test(migrations = false)]
async fn a_member_who_watches_cameras_answers_the_stored_and_the_effective_permissions(
    pool: PgPool,
) {
    migrate(&pool).await;
    let (owner_user, ana, company) = seed(&pool).await;
    let as_owner = || owner(owner_user.id(), company.id());
    let created = add_member(&pool, owner_user.id(), company.id(), json!(["ticket:read"])).await;
    let id = created["data"]["id"].as_str().unwrap().to_string();

    let (patched, patched_body) = send(
        &pool,
        owner_user.id(),
        as_owner(),
        Method::PATCH,
        &format!("/members/{id}"),
        Some(json!({ "permissions": ["camera:watch"] })),
    )
    .await;
    let (_, read) = send(
        &pool,
        owner_user.id(),
        as_owner(),
        Method::GET,
        &format!("/members/{id}"),
        None,
    )
    .await;
    let (_, list) = send(
        &pool,
        owner_user.id(),
        as_owner(),
        Method::GET,
        "/members?page=1&per_page=10",
        None,
    )
    .await;
    let (_, own_company) = send(
        &pool,
        ana.id(),
        member(ana.id(), company.id(), &["camera:watch"]),
        Method::GET,
        "/company",
        None,
    )
    .await;

    assert_eq!(created["data"]["permissions"], json!(["ticket:read"]));
    assert_eq!(
        created["data"]["effective_permissions"],
        json!(["ticket:read"])
    );
    assert_eq!(patched, StatusCode::OK);
    let stored = json!(["camera:watch"]);
    let effective = json!(["camera:read", "camera:watch"]);
    assert_eq!(patched_body["data"]["permissions"], stored);
    assert_eq!(patched_body["data"]["effective_permissions"], effective);
    assert_eq!(read["data"]["permissions"], stored);
    assert_eq!(read["data"]["effective_permissions"], effective);
    let listed = list["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == json!(id))
        .unwrap();
    assert_eq!(listed["permissions"], stored);
    assert_eq!(listed["effective_permissions"], effective);
    assert_eq!(own_company["data"]["membership"]["permissions"], stored);
    assert_eq!(
        own_company["data"]["membership"]["effective_permissions"],
        effective
    );
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT permission FROM party.member_permissions WHERE member_id = $1::uuid",
    )
    .bind(&id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows, ["camera:watch"]);
    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let update = audits
        .iter()
        .find(|row| row["payload"]["action"] == "party.member.update")
        .unwrap();
    assert_eq!(
        update["payload"]["before"]["permissions"],
        json!(["ticket:read"])
    );
    assert_eq!(update["payload"]["after"]["permissions"], stored);
    assert!(
        update["payload"]["before"]
            .get("effective_permissions")
            .is_none()
    );
    assert!(
        update["payload"]["after"]
            .get("effective_permissions")
            .is_none()
    );
}

#[sqlx::test(migrations = false)]
async fn an_owner_answers_no_stored_and_no_effective_permission(pool: PgPool) {
    migrate(&pool).await;
    let (owner_user, _, company) = seed(&pool).await;
    let member_id = company.active_member_of(owner_user.id()).unwrap().id();

    let (_, read) = send(
        &pool,
        owner_user.id(),
        owner(owner_user.id(), company.id()),
        Method::GET,
        &format!("/members/{member_id}"),
        None,
    )
    .await;
    let (_, own_company) = send(
        &pool,
        owner_user.id(),
        owner(owner_user.id(), company.id()),
        Method::GET,
        "/company",
        None,
    )
    .await;

    assert_eq!(read["data"]["permissions"], json!([]));
    assert_eq!(read["data"]["effective_permissions"], json!([]));
    assert_eq!(own_company["data"]["membership"]["permissions"], json!([]));
    assert_eq!(
        own_company["data"]["membership"]["effective_permissions"],
        json!([])
    );
}

#[sqlx::test(migrations = false)]
async fn a_patch_carrying_effective_permissions_answers_400_and_changes_nothing(pool: PgPool) {
    migrate(&pool).await;
    let (owner_user, _, company) = seed(&pool).await;
    let created = add_member(&pool, owner_user.id(), company.id(), json!(["ticket:read"])).await;
    let id = created["data"]["id"].as_str().unwrap().to_string();

    let (status, body) = send(
        &pool,
        owner_user.id(),
        owner(owner_user.id(), company.id()),
        Method::PATCH,
        &format!("/members/{id}"),
        Some(json!({ "permissions": ["camera:watch"], "effective_permissions": ["camera:read"] })),
    )
    .await;
    let (_, read) = send(
        &pool,
        owner_user.id(),
        owner(owner_user.id(), company.id()),
        Method::GET,
        &format!("/members/{id}"),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert_eq!(read["data"]["permissions"], json!(["ticket:read"]));
}

#[sqlx::test(migrations = false)]
async fn each_company_answers_its_own_effective_permissions_for_the_same_user(pool: PgPool) {
    migrate(&pool).await;
    let (owner_user, ana, first) = seed(&pool).await;
    let other_owner = jose();
    register_user(&pool, &other_owner).await;
    let second = Company::new(
        "Fazenda",
        Document::new("11444777000161").unwrap(),
        CompanyKind::Farm,
        other_owner.id(),
    )
    .unwrap();
    register_company(&pool, &second).await;
    add_member(&pool, owner_user.id(), first.id(), json!(["camera:watch"])).await;
    add_member(
        &pool,
        other_owner.id(),
        second.id(),
        json!(["partner:read"]),
    )
    .await;

    let (status, list) = send(
        &pool,
        ana.id(),
        None,
        Method::GET,
        "/companies?page=1&per_page=10",
        None,
    )
    .await;
    let (_, in_first) = send(
        &pool,
        ana.id(),
        member(ana.id(), first.id(), &["camera:watch"]),
        Method::GET,
        "/company",
        None,
    )
    .await;
    let (_, in_second) = send(
        &pool,
        ana.id(),
        member(ana.id(), second.id(), &["partner:read"]),
        Method::GET,
        "/company",
        None,
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let effective_in = |id: Uuid| {
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == json!(id))
            .unwrap()["membership"]["effective_permissions"]
            .clone()
    };
    assert_eq!(
        effective_in(first.id()),
        json!(["camera:read", "camera:watch"])
    );
    assert_eq!(effective_in(second.id()), json!(["partner:read"]));
    assert_eq!(
        in_first["data"]["membership"]["effective_permissions"],
        json!(["camera:read", "camera:watch"])
    );
    assert_eq!(
        in_second["data"]["membership"]["effective_permissions"],
        json!(["partner:read"])
    );
}
