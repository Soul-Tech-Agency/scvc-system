use std::collections::BTreeSet;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

async fn call(pool: &PgPool, request: Request<Body>) -> Value {
    let guard = crate::adapters::partner_purge_guard(pool);
    let response = party::router(
        pool.clone(),
        crate::router::permission_catalog(true),
        guard,
        std::sync::Arc::new(crate::adapters::AuditPaymentAccountChanges::new(
            pool.clone(),
        )),
        std::sync::Arc::new(crate::adapters::PartyEmployeeHistory::new(pool.clone())),
        std::sync::Arc::new(crate::adapters::FiscalNoteDirectory::new(pool.clone())),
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
    sqlx::query_scalar("UPDATE party.users SET confirmed_at = now(), email_proven_at = now(), phone_proven_at = now() WHERE email = $1 RETURNING id")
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

/// One more CNPJ for a partner who has one, as the fiscal documents' API leaves him.
pub async fn second_cnpj_of(pool: &PgPool, company_id: Uuid, partner_id: Uuid, document: &str) {
    sqlx::query(
        "INSERT INTO party.partner_documents (id, company_id, partner_id, document, created_at)
         VALUES ($1, $2, $3, $4, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(partner_id)
    .bind(document)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("UPDATE party.partners SET document = NULL WHERE id = $1")
        .bind(partner_id)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn partner_without_document_of(
    pool: &PgPool,
    owner: Uuid,
    company_id: Uuid,
    name: &str,
    types: &[&str],
) -> Uuid {
    let body = json!({ "name": name, "person_kind": "individual", "types": types });
    let created = call(
        pool,
        as_owner(post("/partners"), owner, company_id)
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    assert!(created["data"]["document"].is_null(), "{created}");
    created["data"]["id"].as_str().unwrap().parse().unwrap()
}

pub async fn payment_account_of(
    pool: &PgPool,
    owner: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    body: Value,
) {
    call(
        pool,
        as_owner(
            post(&format!("/partners/{partner_id}/payment-accounts")),
            owner,
            company_id,
        )
        .body(Body::from(body.to_string()))
        .unwrap(),
    )
    .await;
}

pub async fn product_of(
    pool: &PgPool,
    company_id: Uuid,
    name: &str,
    category: &str,
    subcategory: Option<&str>,
    unit: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO inventory.products
           (id, company_id, name, normalized_name, category, subcategory, unit, created_at)
         VALUES ($1, $2, $3, lower($3), $4, $5, $6, now())
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(name)
    .bind(category)
    .bind(subcategory)
    .bind(unit)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn harvest_of(pool: &PgPool, company_id: Uuid, name: &str, crop: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO inventory.harvests (id, company_id, name, crop, starts_on, ends_on, created_at)
         VALUES ($1, $2, $3, $4, DATE '2025-09-01', DATE '2026-04-30', now())
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(name)
    .bind(crop)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub fn paths_of(batch: &data_export::ExportBatch) -> Vec<String> {
    batch
        .entries
        .iter()
        .map(|entry| entry.path().to_string())
        .collect()
}

pub fn text_of(batch: &data_export::ExportBatch, path: &str) -> String {
    batch
        .entries
        .iter()
        .find(|entry| entry.path() == path)
        .map(|entry| String::from_utf8_lossy(entry.bytes()).into_owned())
        .unwrap_or_default()
}

pub async fn statement_of(
    pool: &PgPool,
    company_id: Uuid,
    month: chrono::NaiveDate,
    retain_until: chrono::NaiveDate,
) -> Uuid {
    let account_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, $3, 'cash', 0, DATE '2019-01-01', now())",
    )
    .bind(account_id)
    .bind(company_id)
    .bind(format!("Conta {account_id}"))
    .execute(pool)
    .await
    .unwrap();
    let file_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
         VALUES ($1, $2, $3, $4, 3)",
    )
    .bind(file_id)
    .bind(company_id)
    .bind(b"OFX".to_vec())
    .bind(vec![7u8; 32])
    .execute(pool)
    .await
    .unwrap();
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.bank_statements
           (id, company_id, account_id, month, format, file_id, period_start, period_end,
            line_count_file, uploaded_by, uploaded_at, retain_until)
         VALUES ($1, $2, $3, $4, 'ofx', $5, $4, ($4 + INTERVAL '1 month' - INTERVAL '1 day')::date,
                 0, $6, now(), $7)",
    )
    .bind(id)
    .bind(company_id)
    .bind(account_id)
    .bind(month)
    .bind(file_id)
    .bind(Uuid::now_v7())
    .bind(retain_until)
    .execute(pool)
    .await
    .unwrap();
    id
}
