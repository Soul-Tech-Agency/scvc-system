use std::sync::{Arc, Mutex};

use axum::http::HeaderMap;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::{COMPANY, COMPANY_B, MULTI, NO_COMPANIES, fake_api, server_with};

type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

async fn multi() -> (super::Server, Seen) {
    let seen = Seen::default();
    let recorder = Arc::clone(&seen);
    let server = server_with(move |resource| {
        fake_api(resource).route(
            "/accounts",
            get(move |headers: HeaderMap| {
                let seen = Arc::clone(&recorder);
                async move {
                    let company = headers
                        .get("x-company-id")
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_owned);
                    seen.lock().unwrap().push(("/accounts".to_owned(), company));
                    Json(json!({ "data": [], "meta": { "page": 1, "per_page": 20, "total": 0 } }))
                }
            }),
        )
    })
    .await;
    (server, seen)
}

#[tokio::test]
async fn list_companies_names_each_company_with_its_scope_and_owner_flag() {
    let (server, _) = multi().await;
    let (error, text) = server.call_as(MULTI, "list_companies", json!({})).await;
    assert!(!error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        body["companies"],
        json!([
            { "id": COMPANY, "name": "Fazenda Boa", "kind": "farm", "scope": "Acesso completo", "owner": true },
            { "id": COMPANY_B, "name": "Armazém Norte", "kind": "grain_merchant", "scope": "Somente consultar", "owner": false },
        ])
    );
}

#[tokio::test]
async fn a_read_with_several_companies_asks_which_one_and_calls_nothing() {
    let (server, seen) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "read",
            json!({ "operation_id": "finance_account_list" }),
        )
        .await;
    assert!(error);
    assert_eq!(
        text,
        "Pergunte ao membro em qual empresa. Use list_companies para ver as empresas desta conexão."
    );
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_read_sends_the_header_of_its_company_and_answers_with_the_company() {
    let (server, seen) = multi().await;
    let response = server
        .rpc(
            Some(MULTI),
            "tools/call",
            json!({ "name": "read", "arguments": {
                "operation_id": "finance_account_list", "company_id": COMPANY_B,
            } }),
        )
        .await;
    let body: Value = response.json().await.unwrap();
    let blocks = body["result"]["content"].as_array().unwrap();
    assert_eq!(blocks[0]["text"], "Empresa: Armazém Norte");
    let answer: Value = serde_json::from_str(blocks[1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        answer["company"],
        json!({ "id": COMPANY_B, "name": "Armazém Norte" })
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [("/accounts".to_owned(), Some(COMPANY_B.to_owned()))]
    );
}

#[tokio::test]
async fn a_company_outside_the_connection_is_refused_without_calling_the_api() {
    let (server, seen) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "read",
            json!({ "operation_id": "finance_account_list",
                    "company_id": "0190a8a8-7b1c-7c3e-8f00-0000000000ff" }),
        )
        .await;
    assert!(error);
    assert_eq!(
        text,
        "Esta empresa não está nesta conexão. Use list_companies."
    );
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_company_consented_read_only_is_never_written_while_another_is_full() {
    let (server, _) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "preview_write",
            json!({ "company_id": COMPANY_B, "items": [
                { "operation_id": "finance_settlement_register", "body": {} },
            ] }),
        )
        .await;
    assert!(error);
    assert_eq!(
        text,
        "Esta empresa está conectada só para consulta. O assistente não grava nela."
    );
}

#[tokio::test]
async fn an_active_introspection_without_companies_is_a_401() {
    let (server, _) = multi().await;
    let response = server
        .rpc(Some(NO_COMPANIES), "tools/list", json!({}))
        .await;
    assert_eq!(response.status(), axum::http::StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_404_while_the_company_is_still_listed_is_not_blamed_on_the_connection() {
    let (server, _) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "read",
            json!({ "operation_id": "finance_title_get", "company_id": COMPANY,
                    "path": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000aa" } }),
        )
        .await;
    assert!(error);
    assert_ne!(
        text,
        "Esta empresa não está nesta conexão. Use list_companies."
    );
}
