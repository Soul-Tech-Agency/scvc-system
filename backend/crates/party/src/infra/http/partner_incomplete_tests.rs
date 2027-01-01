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

pub(super) struct Env {
    pool: PgPool,
    user: Uuid,
    pub(super) company: Uuid,
    user2: Uuid,
    pub(super) company2: Uuid,
}

async fn send(
    pool: &PgPool,
    (company, user): (Uuid, Uuid),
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

impl Env {
    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        send(&self.pool, (self.company, self.user), method, uri, body).await
    }

    async fn post(&self, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, "/partners", Some(body)).await
    }

    async fn patch(&self, id: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, &format!("/partners/{id}"), Some(body))
            .await
    }

    async fn list(&self, query: &str) -> (StatusCode, Value) {
        self.call(Method::GET, &format!("/partners{query}"), None)
            .await
    }
}

pub(super) async fn env(pool: PgPool) -> Env {
    migrate(&pool).await;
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
    Env {
        pool,
        user: first.id(),
        company: own.id(),
        user2: second.id(),
        company2: other.id(),
    }
}

fn id(body: &Value) -> String {
    body["data"]["id"].as_str().unwrap().to_string()
}

fn error(body: &Value) -> (&str, &str, &str) {
    (
        body["error"]["code"].as_str().unwrap_or_default(),
        body["error"]["field"].as_str().unwrap_or_default(),
        body["error"]["message"].as_str().unwrap_or_default(),
    )
}

fn names(body: &Value) -> Vec<&str> {
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect()
}

#[sqlx::test(migrations = false)]
async fn registers_without_document_and_phone_as_incomplete(pool: PgPool) {
    let e = env(pool).await;

    for (name, document) in [
        ("Sem Chave", None),
        ("Nulo", Some(Value::Null)),
        ("Vazio", Some(json!(""))),
        ("Espaços", Some(json!("   "))),
    ] {
        let mut body = json!({"name": name, "person_kind": "individual", "types": ["producer"]});
        if let Some(document) = document {
            body["document"] = document;
        }
        let (status, created) = e.post(body).await;

        assert_eq!(status, StatusCode::CREATED, "{created}");
        let data = &created["data"];
        assert!(data["document"].is_null(), "{data}");
        assert_eq!(data["person_kind"], "individual");
        assert_eq!(data["incomplete"], true);
        assert_eq!(data["missing_fields"], json!(["document", "phone"]));
    }
}

#[sqlx::test(migrations = false)]
async fn a_document_keeps_every_rule_and_gives_the_kind(pool: PgPool) {
    let e = env(pool).await;

    let (status, body) = e
        .post(json!({"name": "A", "document": "529.982.247-24", "types": ["producer"]}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(error(&body).0, "invalid");
    assert_eq!(error(&body).1, "document");

    let (status, body) = e
        .post(json!({"name": "B", "document": "11.222.333/0001-81", "phone": "(14) 98888-7777", "types": ["customer"]}))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["person_kind"], "company");
    assert_eq!(body["data"]["incomplete"], false);
    assert_eq!(body["data"]["missing_fields"], json!([]));

    let (status, body) = e
        .post(json!({"name": "C", "document": "11222333000181", "types": ["customer"]}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(error(&body).0, "partner_document_in_use");
}

#[sqlx::test(migrations = false)]
async fn the_kind_is_required_without_a_document_and_must_agree_with_one(pool: PgPool) {
    let e = env(pool).await;

    let (status, body) = e.post(json!({"name": "A", "types": ["producer"]})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        error(&body),
        (
            "invalid",
            "person_kind",
            "Informe se é pessoa física ou jurídica."
        )
    );

    let (status, body) = e
        .post(json!({"name": "A", "document": "52998224725", "person_kind": "company", "types": ["producer"]}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        error(&body),
        (
            "invalid",
            "document",
            "O CPF/CNPJ não corresponde ao tipo de pessoa."
        )
    );

    let (status, body) = e
        .post(json!({"name": "A", "person_kind": "other", "types": ["producer"]}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[sqlx::test(migrations = false)]
async fn two_partners_without_a_document_and_the_same_name_are_both_saved(pool: PgPool) {
    let e = env(pool).await;

    for _ in 0..2 {
        let (status, body) = e
            .post(json!({"name": "João", "document": null, "person_kind": "individual", "types": ["producer"]}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
}

#[sqlx::test(migrations = false)]
async fn patch_clears_fills_or_keeps_the_document(pool: PgPool) {
    let e = env(pool).await;
    let (_, created) = e
        .post(json!({"name": "A", "document": "11222333000181", "phone": "(14) 98888-7777", "types": ["producer"]}))
        .await;
    let partner = id(&created);

    let (status, kept) = e.patch(&partner, json!({"name": "A2"})).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["data"]["document"], "11222333000181");

    for cleared in [Value::Null, json!(""), json!("  ")] {
        let (status, body) = e.patch(&partner, json!({"document": cleared})).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body["data"]["document"].is_null());
        assert_eq!(body["data"]["person_kind"], "company");
        assert_eq!(body["data"]["missing_fields"], json!(["document"]));
        let (status, body) = e
            .patch(&partner, json!({"document": "11222333000181"}))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    let (_, cleared) = e
        .patch(&partner, json!({"document": null, "phone": ""}))
        .await;
    assert_eq!(cleared["data"]["incomplete"], true);
    assert_eq!(
        cleared["data"]["missing_fields"],
        json!(["document", "phone"])
    );

    let (status, filled) = e
        .patch(
            &partner,
            json!({"document": "529.982.247-25", "phone": "(14) 98888-7777"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{filled}");
    assert_eq!(filled["data"]["incomplete"], false);
    assert_eq!(filled["data"]["missing_fields"], json!([]));
    assert_eq!(filled["data"]["person_kind"], "individual");

    let (status, body) = e.patch(&partner, json!({"person_kind": "company"})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(error(&body).1, "document");

    let (status, body) = e.patch(&partner, json!({"nickname": "x"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_customer_with_several_cnpjs_is_not_incomplete(pool: PgPool) {
    let e = env(pool).await;
    let (_, created) = e
        .post(json!({"name": "Cerealista Exemplo", "document": "11444777000161", "phone": "(14) 98888-7777", "types": ["customer"]}))
        .await;
    let customer = id(&created);
    sqlx::query(
        "INSERT INTO party.partner_documents (id, company_id, partner_id, document, created_at)
         VALUES ($1, $2, $3, '11444777000242', now())",
    )
    .bind(Uuid::now_v7())
    .bind(e.company)
    .bind(customer.parse::<Uuid>().unwrap())
    .execute(&e.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE party.partners SET document = NULL WHERE company_id = $1")
        .bind(e.company)
        .execute(&e.pool)
        .await
        .unwrap();

    let (status, read) = e
        .call(Method::GET, &format!("/partners/{customer}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let (status, renamed) = e
        .patch(&customer, json!({"name": "Cerealista Exemplo SA"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    for body in [&read, &renamed] {
        assert_eq!(body["data"]["document"], Value::Null);
        assert_eq!(body["data"]["incomplete"], false);
        assert_eq!(body["data"]["missing_fields"], json!([]));
    }
    let (_, body) = e.list("?incomplete=true").await;
    assert_eq!(body["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn the_incomplete_filter_combines_and_counts_only_the_company(pool: PgPool) {
    let e = env(pool).await;
    e.post(json!({"name": "Completo", "document": "52998224725", "phone": "(14) 98888-7777", "types": ["producer"]}))
        .await;
    e.post(json!({"name": "Sem Doc", "person_kind": "company", "phone": "(14) 98888-7776", "types": ["carrier"]}))
        .await;
    e.post(json!({"name": "Sem Fone", "document": "11144477735", "types": ["producer"]}))
        .await;
    send(
        &e.pool,
        (e.company2, e.user2),
        Method::POST,
        "/partners",
        Some(json!({"name": "Sem Doc Fora", "person_kind": "individual", "types": ["carrier"]})),
    )
    .await;

    let (status, body) = e.list("?incomplete=true").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(names(&body), ["Sem Fone", "Sem Doc"]);
    assert_eq!(body["meta"]["total"], 2);

    let (_, body) = e.list("?incomplete=false").await;
    assert_eq!(names(&body), ["Completo"]);

    let (_, body) = e.list("?incomplete=true&type=carrier").await;
    assert_eq!(names(&body), ["Sem Doc"]);

    let (_, body) = e.list("?incomplete=true&search=fone").await;
    assert_eq!(names(&body), ["Sem Fone"]);

    let (_, body) = e.list("?incomplete=true&per_page=1").await;
    assert_eq!(body["meta"]["total"], 2);

    let (_, body) = e.list("").await;
    assert_eq!(body["meta"]["total"], 3);
    let listed = body["data"].as_array().unwrap();
    assert!(listed.iter().all(|item| item.get("incomplete").is_some()
        && item.get("missing_fields").is_some()
        && item.get("person_kind").is_some()));
}

#[sqlx::test(migrations = false)]
async fn a_bad_incomplete_value_is_a_bad_request(pool: PgPool) {
    let e = env(pool).await;

    for query in ["?incomplete=foo", "?incomplete=1", "?incomplete="] {
        let (status, body) = e.list(query).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query} {body}");
        assert_eq!(error(&body).0, "bad_request");
    }
}

#[sqlx::test(migrations = false)]
async fn get_answers_a_partner_without_a_document(pool: PgPool) {
    let e = env(pool).await;
    let (_, created) = e
        .post(json!({"name": "A", "person_kind": "company", "phone": "(14) 98888-7777", "types": ["producer"]}))
        .await;

    let (status, body) = e
        .call(Method::GET, &format!("/partners/{}", id(&created)), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["document"].is_null());
    assert_eq!(body["data"]["person_kind"], "company");
    assert_eq!(body["data"]["missing_fields"], json!(["document"]));
}
