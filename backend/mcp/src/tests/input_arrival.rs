//! #107 AC-54: a `finance_input_purchase_register` preview says whether the goods enter the stock,
//! and asks it, only while the API lets a purchase wait for its delivery.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server, server_with};

const ID: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f7";
const NOW: &str = "O insumo entra no estoque ao confirmar.";
const LATER: &str = "O insumo não entra no estoque agora: fica como “Falta receber”.";

/// The preview of a purchase with this answer; `active` is `None` when the settings can't be read.
async fn preview(active: Option<bool>, awaits_delivery: Value) -> Value {
    let server = server_with(move |resource| {
        write_api(resource, Shared::default()).route(
            "/finance/settings",
            get(move || async move {
                match active {
                    Some(active) => {
                        Json(json!({ "data": { "input_receipts_active": active } })).into_response()
                    }
                    None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                }
            }),
        )
    })
    .await;
    let mut body = json!({
        "supplier_id": ID, "purchased_on": "2026-12-20", "category_id": ID,
        "items": [{ "product_id": ID, "quantity": 10, "cost": 50_000 }],
        "installments": [{ "due_on": "2026-12-28", "amount": 50_000 }],
    });
    if !awaits_delivery.is_null() {
        body["awaits_delivery"] = awaits_delivery;
    }
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [
                { "operation_id": "finance_input_purchase_register", "body": body },
            ] }),
        )
        .await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn arrival(shown: &Value) -> Vec<&str> {
    shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| line.contains("estoque"))
        .collect()
}

#[tokio::test]
async fn a_purchase_that_may_wait_says_whether_the_goods_enter_the_stock() {
    for (answer, line) in [(false, NOW), (true, LATER)] {
        let shown = preview(Some(true), json!(answer)).await;

        assert_eq!(arrival(&shown), [line], "{shown}");
        assert!(!shown["apply"].is_null(), "{shown}");
    }
}

#[tokio::test]
async fn a_purchase_that_may_wait_without_the_answer_is_not_ready() {
    let shown = preview(Some(true), Value::Null).await;

    let item = &shown["items"][0];
    assert!(arrival(&shown).is_empty(), "{shown}");
    assert_eq!(item["ready"], false, "{shown}");
    assert_eq!(item["check"]["code"], "arrival_required", "{shown}");
    assert_eq!(
        item["check"]["message"], "Informe se o insumo já chegou.",
        "{shown}"
    );
    assert!(shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn a_purchase_that_never_waits_is_asked_nothing() {
    let shown = preview(Some(false), Value::Null).await;

    assert!(arrival(&shown).is_empty(), "{shown}");
    assert!(!shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn a_purchase_that_can_t_wait_yet_is_not_ready_when_it_says_it_waits() {
    let shown = preview(Some(false), json!(true)).await;

    let item = &shown["items"][0];
    assert!(arrival(&shown).is_empty(), "{shown}");
    assert_eq!(item["ready"], false, "{shown}");
    assert_eq!(
        item["check"]["code"], "input_receipt_unavailable",
        "{shown}"
    );
    assert_eq!(
        item["check"]["message"], "Ainda não é possível registrar uma compra que não chegou.",
        "{shown}"
    );
    assert!(shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn with_the_settings_unread_the_preview_still_says_that_the_goods_enter() {
    let shown = preview(None, Value::Null).await;

    assert_eq!(arrival(&shown), [NOW], "{shown}");
    assert!(!shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn the_note_a_purchase_is_opened_from_is_never_offered() {
    let server = server().await;

    let (is_error, text) = server
        .call_as(
            FULL,
            "describe_operation",
            json!({ "operation_id": "finance_input_purchase_register" }),
        )
        .await;

    assert!(!is_error, "{text}");
    let described: Value = serde_json::from_str(&text).unwrap();
    let fields = &described["body"]["properties"];
    assert!(fields["awaits_delivery"].is_object(), "{fields}");
    for field in ["fiscal_invoice_id", "confirm_duplicate"] {
        assert!(fields.get(field).is_none(), "{field}: {fields}");
    }
}
