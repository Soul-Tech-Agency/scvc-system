//! AC-8c, over `hidden_names`: the mark in the path or the query of a request, a note approved with
//! a hidden text in it, and a change over what the assistant could not read. The API is faked.

use std::sync::Arc;

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, EMPLOYEE, FULL, WRITER, server_over, server_with};
use crate::catalog::{Catalog, OPENAPI};
use crate::enrichers::NOTE_MASKED;
use crate::operations::Operations;
use crate::privacy::{MARKED, UNAVAILABLE};

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const PLAIN_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000015";
const NAME: &str = "José da Silva";
const OTHER: &str = "Maria das Dores";
const CPF: &str = "111.444.777-35";

async fn employees() -> Json<Value> {
    Json(json!({
        "data": [
            { "id": EMPLOYEE, "name": NAME, "document": "11144477735" },
            { "id": OTHER_EMPLOYEE, "name": OTHER, "document": null },
        ],
        "namesakes": [CLIENT_NAME],
        "payroll_record_ids": [], "payroll_category_ids": [],
    }))
}

async fn server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        Router::new()
            .route("/assistant/employees", get(employees))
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

#[tokio::test]
async fn a_write_with_the_mark_in_its_path_or_query_is_refused_before_the_preview() {
    let (server, ledger) = server().await;
    for (path, query) in [
        (json!({ "id": "[funcionário]" }), json!({})),
        (
            json!({ "id": TITLE }),
            json!({ "version": "[funcionário]" }),
        ),
    ] {
        let (is_error, text) = server
            .call_as(
                FULL,
                "preview_write",
                json!({ "items": [{
                    "operation_id": "finance_title_remove", "path_params": path, "query": query,
                }] }),
            )
            .await;
        assert!(is_error, "{text}");
        assert_eq!(text, format!("Item 0: {MARKED}"));
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_preview_read_with_the_mark_in_its_path_query_or_body_is_refused() {
    let (server, _) = server().await;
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
                    "company_id": COMPANY, "operation_id": "finance_title_not_charged_preview",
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
        "kind": "adjustment", "direction": "increase", "reason": "Conferido na balança",
        "occurred_at": "2026-09-15T12:00:00Z",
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
async fn the_stock_check_and_the_stock_apply_mask_the_apis_texts() {
    let server = stock_server().await;
    let (is_error, text) = server
        .call_as(FULL, "preview_write", movement(SHORT_PRODUCT))
        .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    let item = &shown["items"][0];
    assert_eq!(item["check"]["message"], "Fechado por [funcionário].");
    assert_eq!(item["check"]["balance"]["note"], "Lote de [funcionário]");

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
const CLIENT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000046";
const CLIENT_NAME: &str = "José da Silva Santos";
const OTHER_EMPLOYEE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000047";
const STORED_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000045";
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
                                "code": "invalid", "message": format!("Falta o dado de {OTHER}."),
                            } })),
                        );
                    }
                    let typed = body["additional_info"].as_str().unwrap_or_default();
                    (
                        StatusCode::OK,
                        Json(json!({ "data": {
                            "operation": "issue", "sale_id": body["sale_id"],
                            "environment": "production", "series": 1, "expected_number": 12,
                            "buyer_id": CLIENT, "buyer_name": CLIENT_NAME,
                            "tax_rule": { "id": PRODUCT, "name": "Venda" },
                            "document": {
                                "environment": "production", "series": 1,
                                "recipient": { "document": "52998224725", "name": CLIENT_NAME },
                                "items": [{
                                    "description": "Milho", "ncm": "10059010", "cfop": "5101",
                                    "quantity_grams": 1000, "unit_price": 217, "value": 217,
                                }],
                                "transport": { "mode": "none", "carrier": null, "plates": [] },
                                "installments": [], "total": 217,
                                "additional_info": format!("{}{}", if body["sale_id"] == STORED_SALE {
                                    format!("Lote de {OTHER}. ")
                                } else {
                                    String::new()
                                }, typed.trim()),
                            },
                            "notes": [format!("Pesagem feita por {OTHER}")],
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
            "body": { "sale_id": sale, "additional_info": format!(" {typed} ") },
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
    assert!(
        summary.contains(&format!("Emitir nota fiscal da venda para {CLIENT_NAME}")),
        "{summary}"
    );
    assert!(!summary.contains(NOTE_MASKED), "{summary}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        shown["items"][0]["detail"]["document"]["recipient"]["name"],
        CLIENT_NAME
    );

    let (is_error, text) = server
        .call_as(FULL, "preview_write", issue(STORED_SALE))
        .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    let lines = shown["items"][0]["lines"].as_array().unwrap();
    assert!(lines.contains(&json!(format!(
        "Informações adicionais: Lote de [funcionário]. {typed}"
    ))));
    assert!(lines.contains(&json!(NOTE_MASKED)), "{lines:?}");
    let summary = ledger.lock().unwrap().previews[1][0]["summary"].clone();
    assert!(
        summary.as_array().unwrap().contains(&json!(NOTE_MASKED)),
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

const REQUEST: &str = "0190a8a8-7b1c-7c3e-8f00-000000000080";
const NAMED_REQUEST: &str = "0190a8a8-7b1c-7c3e-8f00-000000000081";
const UNREAD: &str = "0190a8a8-7b1c-7c3e-8f00-000000000082";
const QUOTE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000083";

async fn stored_server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        let read = |data: fn(String) -> Value| {
            get(move |Path(id): Path<String>| async move {
                if id == UNREAD {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                Json(json!({ "data": data(id) })).into_response()
            })
        };
        Router::new()
            .route("/assistant/employees", get(employees))
            .route(
                "/purchase-requests/{id}",
                read(|id| {
                    let by = if id == NAMED_REQUEST {
                        NAME.to_owned()
                    } else {
                        format!("Primo de {NAME}")
                    };
                    json!({
                        "id": id, "version": 4, "item": "Correia",
                        "bought": { "bought_by": by, "bought_on": "2026-10-01" },
                        "quotes": [{ "id": QUOTE, "store_name": NAME, "total": 900 }],
                    })
                }),
            )
            .route(
                "/tickets/{id}",
                read(|id| {
                    json!({
                        "id": id,
                        "manual": { "source_document": format!("Romaneio de {NAME}") },
                        "scale_removal": {
                            "reason": "other",
                            "reason_note": if id == NAMED_REQUEST {
                                "Teste".to_owned()
                            } else {
                                format!("Avisado por {NAME}")
                            },
                        },
                    })
                }),
            )
            .route(
                "/partners/{id}",
                read(|id| json!({ "id": id, "types": ["producer"], "name": NAME })),
            )
            .fallback_service(write_api(resource, shared))
    })
    .await;
    (server, ledger)
}

fn stored_write(operation_id: &str, id: &str, body: Value) -> Value {
    let mut path = json!({ "id": id });
    if operation_id == "procurement_quote_update" {
        path["quote_id"] = json!(QUOTE);
    }
    json!({ "items": [{ "operation_id": operation_id, "path_params": path, "body": body }] })
}

#[tokio::test]
async fn a_field_stored_under_another_name_is_read_before_it_is_replaced() {
    let (server, ledger) = stored_server().await;
    let removal = "weighing_ticket_scale_removal_reason_set";
    let request = "procurement_purchase_request_update";
    for (operation, body) in [
        (request, json!({ "bought_by": "Rui" })),
        (removal, json!({ "note": "Engano", "reason": "other" })),
        (
            "weighing_ticket_update",
            json!({ "source_document": "Romaneio 7", "reason": "Correção" }),
        ),
    ] {
        let (is_error, text) = server
            .call_as(
                FULL,
                "preview_write",
                stored_write(operation, REQUEST, body),
            )
            .await;
        assert!(is_error, "{text}");
        assert_eq!(text, format!("Item 0: {MARKED}"), "{operation}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());

    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            stored_write(
                removal,
                NAMED_REQUEST,
                json!({ "note": "Engano", "reason": "other" }),
            ),
        )
        .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        shown["items"][0]["before"],
        json!({ "note": "Teste", "reason": "other" })
    );
}

#[tokio::test]
async fn a_whole_name_the_filter_removed_is_shown_as_the_mark_in_before() {
    let (server, _) = stored_server().await;
    for (token, tool, arguments, field) in [
        (
            FULL,
            "preview_write",
            stored_write(
                "procurement_purchase_request_update",
                NAMED_REQUEST,
                json!({ "bought_by": "Rui" }),
            ),
            "bought_by",
        ),
        (
            FULL,
            "preview_write",
            stored_write(
                "procurement_quote_update",
                REQUEST,
                json!({ "store_name": "Loja" }),
            ),
            "store_name",
        ),
        (
            WRITER,
            "party_preview_partners",
            json!({ "items": [{
                "action": "update", "id": NAMED_REQUEST, "body": { "name": "Produtor" },
            }] }),
            "name",
        ),
    ] {
        let (is_error, text) = server.call_as(token, tool, arguments).await;
        assert!(!is_error, "{field}: {text}");
        assert!(!text.contains(NAME), "{text}");
        let shown: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            shown["items"][0]["before"][field], "[funcionário]",
            "{text}"
        );
        assert!(!shown["apply"].is_null());
    }
}

#[tokio::test]
async fn a_change_is_refused_when_its_current_record_is_not_read() {
    let (server, ledger) = stored_server().await;
    for (operation, body) in [
        (
            "procurement_purchase_request_update",
            json!({ "bought_by": "Rui" }),
        ),
        ("procurement_quote_update", json!({ "store_name": "Loja" })),
        (
            "weighing_ticket_scale_removal_reason_set",
            json!({ "note": "Engano", "reason": "other" }),
        ),
        ("party_partner_update", json!({ "name": "Produtor" })),
    ] {
        let (is_error, text) = server
            .call_as(FULL, "preview_write", stored_write(operation, UNREAD, body))
            .await;
        assert!(is_error, "{operation}: {text}");
    }
    let (is_error, text) = server
        .call_as(
            WRITER,
            "party_preview_partners",
            json!({ "items": [{
                "action": "update", "id": UNREAD, "body": { "name": "Produtor" },
            }] }),
        )
        .await;
    assert!(is_error, "{text}");
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_change_whose_record_is_not_found_is_refused_without_a_confirmation() {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_over(
        move |resource| {
            Router::new()
                .route("/assistant/employees", get(employees))
                .route(
                    "/titles",
                    get(|| async {
                        Json(json!({ "data": [{ "id": TITLE, "description": "Energia" }] }))
                    }),
                )
                .fallback_service(write_api(resource, shared))
        },
        |state| {
            let mut document: Value = serde_json::from_str(OPENAPI).unwrap();
            document["paths"]["/titles/{id}"]
                .as_object_mut()
                .unwrap()
                .remove("get");
            state.catalog = Catalog::from_openapi(&document, Operations::embedded().unwrap());
        },
    )
    .await;
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            edit(PLAIN_TITLE, json!({ "description": "Luz" })),
        )
        .await;
    assert!(is_error, "{text}");
    assert_eq!(text, format!("Item 0: {UNAVAILABLE}"));
    assert_eq!(
        UNAVAILABLE,
        "Este registro não está disponível para o assistente."
    );
    assert!(ledger.lock().unwrap().previews.is_empty());

    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            edit(TITLE, json!({ "description": "Luz" })),
        )
        .await;
    assert!(!is_error, "{text}");
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);
}

/// The answers left out bring the name alone: there only `namesakes` keeps a partner's whole.
#[test]
fn every_partner_name_in_the_spec_has_its_id_beside_it() {
    let openapi: Value = serde_json::from_str(OPENAPI).unwrap();
    let missing: Vec<&String> = openapi["components"]["schemas"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, schema)| {
            let Some(fields) = schema["properties"].as_object() else {
                return false;
            };
            crate::privacy::PARTNER_NAMES.iter().any(|name| {
                let id = format!("{}id", name.strip_suffix("name").unwrap());
                fields.contains_key(*name) && !fields.contains_key(&id)
            })
        })
        .map(|(schema, _)| schema)
        .collect();
    assert_eq!(
        missing,
        [
            "AlikeInputPurchaseData",
            "BrokerDebitData",
            "ContractNoticeData",
            "CorrectionPreviewData",
            "EntryReversalPreviewData",
            "GuidePayableData",
            "LinkableContractData",
            "NotChargedLiveCommissionData",
            "OpenTicketBody",
            "OpenTicketData",
            "PurchaseWaitingForNoteData",
            "SuggestionCandidateData",
            "VoidingNoteData",
        ]
    );
}
