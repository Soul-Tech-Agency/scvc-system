//! An employee's name or CPF inside a text is read as "[funcionário]", and a write whose text
//! carries that mark is refused before its preview.

use std::sync::Arc;

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{EMPLOYEE, FULL, TOKEN, WRITER, server_with};
use crate::privacy::MARKED;

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const REFUSED_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000014";
const NAME: &str = "José da Silva";
const CPF: &str = "111.444.777-35";

async fn server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        Router::new()
            .route(
                "/assistant/employees",
                get(|| async {
                    Json(json!({
                        "data": [{ "id": EMPLOYEE, "name": NAME, "document": "11144477735" }],
                        "payroll_record_ids": [], "payroll_category_ids": [],
                    }))
                }),
            )
            .route(
                "/titles/{id}",
                get(|Path(id): Path<String>| async move {
                    if id == REFUSED_TITLE {
                        return (
                            StatusCode::CONFLICT,
                            Json(json!({ "error": {
                                "code": "busy", "message": format!("Em uso por {NAME}."),
                            } })),
                        )
                            .into_response();
                    }
                    Json(json!({ "data": {
                        "id": id, "origin": "manual", "version": 3,
                        "description": format!("Vale de {NAME}, CPF {CPF}"),
                        "partner_id": "p1", "partner_name": "Produtor",
                        "installments": [{ "number": 1, "due_on": "2026-11-10", "amount": 1000,
                            "open": 1000, "notes": format!("Combinado com {NAME}") }],
                    } }))
                    .into_response()
                })
                .patch(|| async {
                    (
                        StatusCode::CONFLICT,
                        Json(json!({ "error": {
                            "code": "conflict", "message": format!("{NAME} já alterou este registro."),
                        } })),
                    )
                }),
            )
            .fallback_service(write_api(resource, shared))
    })
    .await;
    (server, ledger)
}

fn edit(body: Value) -> Value {
    json!({ "items": [{
        "operation_id": "finance_title_update", "path_params": { "id": TITLE }, "body": body,
    }] })
}

fn clean(text: &str) {
    assert!(!text.contains(NAME) && !text.contains(CPF), "{text}");
}

#[tokio::test]
async fn a_read_masks_the_texts_in_every_scope() {
    let (server, _) = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, text) = server
            .call_as(
                token,
                "read",
                json!({ "operation_id": "finance_title_get", "path": { "id": TITLE } }),
            )
            .await;
        assert!(!is_error, "{text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            body["data"]["description"],
            "Vale de [funcionário], CPF [funcionário]"
        );
        assert_eq!(
            body["data"]["installments"][0]["notes"],
            "Combinado com [funcionário]"
        );
        assert_eq!(body["data"]["partner_name"], "Produtor");
        clean(&text);
    }
}

#[tokio::test]
async fn an_error_message_of_the_api_is_masked_in_a_read_and_in_a_preview() {
    let (server, _) = server().await;
    let (is_error, text) = server
        .call_as(
            FULL,
            "read",
            json!({ "operation_id": "finance_title_get", "path": { "id": REFUSED_TITLE } }),
        )
        .await;
    assert!(is_error);
    assert_eq!(text, "Em uso por [funcionário].");
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "items": [{
                "operation_id": "finance_title_update",
                "path_params": { "id": REFUSED_TITLE }, "body": { "description": "Luz" },
            }] }),
        )
        .await;
    assert!(is_error);
    assert_eq!(text, "Item 0: Em uso por [funcionário].");
    let (is_error, text) = server
        .call_as(
            WRITER,
            "finance_preview_titles",
            json!({ "items": [{
                "action": "update", "id": REFUSED_TITLE, "body": { "description": "Luz" },
            }] }),
        )
        .await;
    assert!(is_error);
    assert_eq!(text, "Item 0: Em uso por [funcionário].");
}

#[tokio::test]
async fn a_preview_and_its_result_are_masked_and_the_body_goes_as_sent() {
    let (server, ledger) = server().await;
    let (is_error, text) = server
        .call_as(FULL, "preview_write", edit(json!({ "description": "Luz" })))
        .await;
    assert!(!is_error, "{text}");
    clean(&text);
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        shown["items"][0]["before"]["description"],
        "Vale de [funcionário], CPF [funcionário]"
    );
    assert_eq!(shown["apply"]["items"][0]["body"]["description"], "Luz");
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);

    let (is_error, text) = server
        .call_as(FULL, "apply_confirmed", shown["apply"].clone())
        .await;
    assert!(!is_error, "{text}");
    clean(&text);
    let done: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        done["items"][0]["message"],
        "[funcionário] já alterou este registro."
    );
}

#[tokio::test]
async fn a_text_typed_with_the_name_is_shown_masked_and_sent_as_typed() {
    let (server, _) = server().await;
    let typed = format!("Vale de {NAME}");
    let (is_error, text) = server
        .call_as(FULL, "preview_write", edit(json!({ "description": typed })))
        .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        shown["items"][0]["after"]["description"],
        "Vale de [funcionário]"
    );
    assert_eq!(shown["apply"]["items"][0]["body"]["description"], typed);
}

#[tokio::test]
async fn a_write_that_carries_the_mark_is_refused_before_the_preview() {
    let (server, ledger) = server().await;
    let marked = json!({ "description": "Vale de [funcionário], corrigido" });
    let typed = json!({ "items": [{ "action": "update", "id": TITLE, "body": marked }] });
    let created = json!({ "items": [{ "action": "create", "body": {
        "name": "[Funcionario]", "types": ["producer"],
    } }] });
    for (token, tool, arguments) in [
        (FULL, "preview_write", edit(marked.clone())),
        (WRITER, "preview_write", edit(marked.clone())),
        (WRITER, "finance_preview_titles", typed),
        (WRITER, "party_preview_partners", created),
    ] {
        let (is_error, text) = server.call_as(token, tool, arguments).await;
        assert!(is_error, "{tool}: {text}");
        assert_eq!(text, format!("Item 0: {MARKED}"), "{tool}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}
