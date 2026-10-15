use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

async fn call(pool: &PgPool, request: Request<Body>) -> Value {
    let response = party::router(
        pool.clone(),
        party::PERMISSIONS
            .iter()
            .chain(inventory::PERMISSIONS)
            .copied()
            .collect(),
    )
    .oneshot(request)
    .await
    .unwrap();
    let status = response.status();
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
            .unwrap_or(Value::Null);
    assert!(status.is_success(), "{status} {body}");
    body
}

fn post(path: &str) -> axum::http::request::Builder {
    Request::post(path).header("content-type", "application/json")
}

pub async fn sign_up(pool: &PgPool, email: &str, phone: &str, document: &str) -> Uuid {
    let body = json!({
        "name": "Pessoa",
        "email": email,
        "phone": phone,
        "document": document,
        "confirmation_channel": "email"
    });
    call(
        pool,
        post("/users")
            .extension(Caller::new(None, CallerKind::Anonymous))
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    sqlx::query_scalar("UPDATE party.users SET confirmed_at = now() WHERE email = $1 RETURNING id")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn company_of(pool: &PgPool, owner: Uuid, document: &str) -> Uuid {
    let body = json!({ "name": "Cerealista", "document": document, "kind": "grain_merchant" });
    let created = call(
        pool,
        post("/companies")
            .extension(Caller::new(None, CallerKind::User(owner)))
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    created["data"]["id"].as_str().unwrap().parse().unwrap()
}

fn as_owner(
    builder: axum::http::request::Builder,
    owner: Uuid,
    company_id: Uuid,
) -> axum::http::request::Builder {
    builder
        .extension(Caller::new(None, CallerKind::User(owner)))
        .extension(Actor::user(None, owner, company_id, true, BTreeSet::new()))
}

pub async fn add_member(
    pool: &PgPool,
    owner: Uuid,
    company_id: Uuid,
    contact: &str,
    permissions: &[&str],
) {
    let body = json!({ "contact": contact, "role": "restricted", "permissions": permissions });
    call(
        pool,
        as_owner(post("/members"), owner, company_id)
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
}

pub async fn partner_of(
    pool: &PgPool,
    owner: Uuid,
    company_id: Uuid,
    name: &str,
    document: &str,
) -> Uuid {
    let body = json!({
        "name": name,
        "phone": "(14) 98888-7777",
        "document": document,
        "types": ["producer"]
    });
    let created = call(
        pool,
        as_owner(post("/partners"), owner, company_id)
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    created["data"]["id"].as_str().unwrap().parse().unwrap()
}
