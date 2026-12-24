//! An employee's name or CPF inside a text is read as "[funcionário]", and a write whose text
//! carries that mark is refused before its preview.

use std::sync::Arc;

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{EMPLOYEE, FULL, TOKEN, WRITER, server_with};
use crate::privacy::MARKED;

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const PLAIN_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000015";
const REFUSED_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000014";
const NAME: &str = "José da Silva";
const CPF: &str = "111.444.777-35";

async fn employees() -> Json<Value> {
    Json(json!({
        "data": [{ "id": EMPLOYEE, "name": NAME, "document": "11144477735" }],
        "payroll_record_ids": [], "payroll_category_ids": [],
    }))
}

async fn server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        Router::new()
            .route(
                "/assistant/employees",
                get(employees),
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
                        "description": if id == PLAIN_TITLE {
                            "Energia".to_owned()
                        } else {
                            format!("Vale de {NAME}, CPF {CPF}")
                        },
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

fn edit(id: &str, body: Value) -> Value {
    json!({ "items": [{
        "operation_id": "finance_title_update", "path_params": { "id": id }, "body": body,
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
async fn a_failure_without_a_lookup_of_the_employees_answers_a_fixed_text() {
    let server = server_with(|resource| {
        Router::new()
            .route(
                "/assistant/employees",
                get(|| async {
                    (
                        StatusCode::FORBIDDEN,
                        Json(json!({ "error": { "code": "forbidden", "message": "Sem acesso." } })),
                    )
                }),
            )
            .fallback_service(write_api(resource, Shared::default()))
    })
    .await;
    for (tool, arguments, expected) in [
        (
            "read",
            json!({ "operation_id": "finance_title_get", "path": { "id": TITLE } }),
            "Sem acesso.",
        ),
        (
            "apply_confirmed",
            json!({ "confirmation": "x" }),
            "O sistema não conseguiu atender o pedido.",
        ),
    ] {
        let (is_error, text) = server.call_as(FULL, tool, arguments).await;
        assert!(is_error);
        assert_eq!(text, expected, "{tool}");
    }
}

#[tokio::test]
async fn a_failure_without_a_status_is_masked_too() {
    let (server, _) = server().await;
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "items": [{
                "operation_id": "finance_title_update", "path_params": { "id": PLAIN_TITLE },
                "body": { "description": "Luz", format!("campo de {NAME}"): 1 },
            }] }),
        )
        .await;
    assert!(is_error);
    clean(&text);
    assert!(text.contains("[funcionário]"), "{text}");
}

#[tokio::test]
async fn a_removal_shows_the_record_it_read_masked() {
    let (server, _) = server().await;
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "items": [{
                "operation_id": "finance_title_remove", "path_params": { "id": TITLE },
            }] }),
        )
        .await;
    assert!(!is_error, "{text}");
    clean(&text);
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        shown["items"][0]["before"]["description"],
        "Vale de [funcionário], CPF [funcionário]"
    );
}

#[tokio::test]
async fn a_typed_text_is_shown_and_sent_as_typed_and_the_apis_answer_is_masked() {
    let (server, ledger) = server().await;
    let typed = format!("Vale de {NAME}");
    for (token, tool, arguments) in [
        (
            FULL,
            "preview_write",
            edit(PLAIN_TITLE, json!({ "description": typed })),
        ),
        (
            WRITER,
            "preview_write",
            edit(PLAIN_TITLE, json!({ "description": typed })),
        ),
        (
            WRITER,
            "finance_preview_titles",
            json!({ "items": [{
                "action": "update", "id": PLAIN_TITLE, "body": { "description": typed },
            }] }),
        ),
    ] {
        let (is_error, text) = server.call_as(token, tool, arguments).await;
        assert!(!is_error, "{tool}: {text}");
        let shown: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(shown["items"][0]["before"]["description"], "Energia");
        assert_eq!(shown["items"][0]["after"]["description"], typed);
        assert_eq!(shown["apply"]["items"][0]["body"]["description"], typed);
        assert_eq!(
            ledger.lock().unwrap().previews.last().unwrap(),
            &shown["apply"]["items"]
        );

        let (is_error, text) = server
            .call_as(token, "apply_confirmed", shown["apply"].clone())
            .await;
        assert!(!is_error, "{text}");
        let done: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            done["items"][0]["message"],
            "[funcionário] já alterou este registro."
        );
        assert_eq!(
            done.get("previewed"),
            shown["apply"]["items"][0]
                .get("summary")
                .map(|summary| json!([summary]))
                .as_ref()
        );
    }
}

#[tokio::test]
async fn a_write_that_carries_or_replaces_the_mark_is_refused_before_the_preview() {
    let (server, ledger) = server().await;
    let marked = json!({ "description": "Vale de [funcionário], corrigido" });
    let typed =
        |body: Value| json!({ "items": [{ "action": "update", "id": TITLE, "body": body }] });
    let created = json!({ "items": [{ "action": "create", "body": {
        "name": "[Funcionario]", "types": ["producer"],
    } }] });
    let new_text = json!({ "description": "Luz" });
    let installments = json!({ "installments": [{ "due_on": "2026-11-10", "amount": 1000 }] });
    let in_path = json!({ "items": [{
        "operation_id": "finance_title_remove", "path_params": { "id": "[funcionário]" },
    }] });
    let in_query = json!({ "items": [{
        "operation_id": "finance_title_remove", "path_params": { "id": TITLE },
        "query": { "version": "[funcionário]" },
    }] });
    for (token, tool, arguments) in [
        (FULL, "preview_write", edit(PLAIN_TITLE, marked.clone())),
        (WRITER, "preview_write", edit(PLAIN_TITLE, marked.clone())),
        (WRITER, "finance_preview_titles", typed(marked)),
        (WRITER, "party_preview_partners", created),
        (FULL, "preview_write", edit(TITLE, new_text.clone())),
        (FULL, "preview_write", edit(TITLE, installments)),
        (WRITER, "preview_write", edit(TITLE, new_text.clone())),
        (WRITER, "finance_preview_titles", typed(new_text)),
        (FULL, "preview_write", in_path),
        (FULL, "preview_write", in_query),
    ] {
        let (is_error, text) = server.call_as(token, tool, arguments.clone()).await;
        assert!(is_error, "{tool}: {text}");
        assert_eq!(text, format!("Item 0: {MARKED}"), "{tool} {arguments}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_preview_read_with_the_mark_in_its_path_query_or_body_is_refused() {
    let (server, _) = server().await;
    let company = super::COMPANY;
    let body = json!({ "reason": "Acordo" });
    for (path, query, body) in [
        (json!({ "id": "[funcionário]" }), json!({}), body.clone()),
        (
            json!({ "id": TITLE }),
            json!({ "q": "[funcionário]" }),
            body,
        ),
        (
            json!({ "id": TITLE }),
            json!({}),
            json!({ "reason": "Acordo com [funcionário]" }),
        ),
    ] {
        let (is_error, text) = server
            .call_as(
                FULL,
                "read",
                json!({
                    "company_id": company, "operation_id": "finance_title_not_charged_preview",
                    "path": path, "query": query, "body": body,
                }),
            )
            .await;
        assert!(is_error);
        assert_eq!(text, MARKED);
    }
}

const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000070";
const SHORT_PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000071";

fn movement(product: &str) -> Value {
    json!({ "items": [{ "operation_id": "inventory_movement_register", "body": {
        "kind": "adjustment", "direction": "increase", "reason": format!("Conferido por {NAME}"),
        "occurred_at": "2026-09-29T12:00:00Z",
        "lines": [{ "product_id": product, "quantity": 1000 }],
    } }] })
}

async fn stock_server() -> super::Server {
    server_with(|resource| {
        Router::new()
            .route("/assistant/employees", get(employees))
            .route(
                "/movements/batch/preview",
                post(|Json(body): Json<Value>| async move {
                    if body.to_string().contains(SHORT_PRODUCT) {
                        return (
                            StatusCode::UNPROCESSABLE_ENTITY,
                            Json(json!({ "error": {
                                "code": "invalid", "index": 0,
                                "message": format!("Fechado por {NAME}."),
                                "balance": { "note": format!("Lote de {NAME}") },
                            } })),
                        );
                    }
                    (
                        StatusCode::OK,
                        Json(json!({ "data": {
                            "balance_checked": true, "balances": [], "negative_balances": [],
                        } })),
                    )
                }),
            )
            .route(
                "/movements/batch",
                post(|| async {
                    (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": {
                            "code": "invalid", "index": 0,
                            "message": format!("Fechado por {NAME}."),
                        } })),
                    )
                }),
            )
            .fallback_service(write_api(resource, Shared::default()))
    })
    .await
}

#[tokio::test]
async fn the_stock_check_and_the_stock_apply_mask_the_apis_texts_only() {
    let server = stock_server().await;
    let (is_error, text) = server
        .call_as(FULL, "preview_write", movement(SHORT_PRODUCT))
        .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    let item = &shown["items"][0];
    assert_eq!(item["check"]["message"], "Fechado por [funcionário].");
    assert_eq!(item["check"]["balance"]["note"], "Lote de [funcionário]");
    assert_eq!(item["after"]["reason"], format!("Conferido por {NAME}"));

    let (is_error, text) = server
        .call_as(FULL, "preview_write", movement(PRODUCT))
        .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    let (is_error, text) = server
        .call_as(FULL, "apply_confirmed", shown["apply"].clone())
        .await;
    assert!(!is_error, "{text}");
    let done: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(done["items"][0]["message"], "Fechado por [funcionário].");
    assert_eq!(
        done["previewed"],
        json!([shown["apply"]["items"][0]["summary"]])
    );
}

const SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000040";
const REFUSED_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000044";

#[tokio::test]
async fn an_invoice_is_approved_with_the_text_typed_and_the_apis_texts_masked() {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        Router::new()
            .route("/assistant/employees", get(employees))
            .route(
                "/invoices/issue/preview",
                post(|Json(body): Json<Value>| async move {
                    if body["sale_id"] == REFUSED_SALE {
                        return (
                            StatusCode::UNPROCESSABLE_ENTITY,
                            Json(json!({ "error": {
                                "code": "invalid", "message": format!("Falta o dado de {NAME}."),
                            } })),
                        );
                    }
                    let typed = body["additional_info"].as_str().unwrap_or_default();
                    (
                        StatusCode::OK,
                        Json(json!({ "data": {
                            "operation": "issue", "sale_id": body["sale_id"],
                            "environment": "production", "series": 1, "expected_number": 12,
                            "buyer_name": "Produtor",
                            "tax_rule": { "id": PRODUCT, "name": "Venda" },
                            "document": {
                                "environment": "production", "series": 1,
                                "recipient": { "document": "52998224725", "name": "Produtor" },
                                "items": [{
                                    "description": "Milho", "ncm": "10059010", "cfop": "5101",
                                    "quantity_grams": 1000, "unit_price": 217, "value": 217,
                                }],
                                "transport": { "mode": "none", "carrier": null, "plates": [] },
                                "installments": [], "total": 217,
                                "additional_info": typed,
                            },
                            "notes": [format!("Pesagem feita por {NAME}")],
                            "document_sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                        } })),
                    )
                }),
            )
            .fallback_service(write_api(resource, shared))
    })
    .await;
    let typed = format!("Entregue a {NAME}, CPF {CPF}");
    let issue = |sale: &str| {
        json!({ "items": [{
            "operation_id": "fiscal_invoice_issue",
            "body": { "sale_id": sale, "additional_info": typed },
        }] })
    };
    let (is_error, text) = server.call_as(FULL, "preview_write", issue(SALE)).await;
    assert!(!is_error, "{text}");
    let summary = ledger.lock().unwrap().previews[0][0]["summary"].to_string();
    assert!(
        summary.contains(&format!("Informações adicionais: {typed}")),
        "{summary}"
    );
    assert!(
        summary.contains("Pesagem feita por [funcionário]"),
        "{summary}"
    );

    let (is_error, text) = server
        .call_as(FULL, "preview_write", issue(REFUSED_SALE))
        .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        shown["items"][0]["check"]["message"],
        "Falta o dado de [funcionário]."
    );
    assert!(shown["apply"].is_null());
}
