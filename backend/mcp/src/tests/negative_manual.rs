//! Wave 0 (tests first) of #82: a confirmed batch of stock movements is
//! written whole or not at all (AC-14), and the stock-movement preview runs
//! the write's checks before any token is issued (AC-21, AC-23). The fake API
//! commits each `POST /movements` it accepts; the atomic mechanism is the
//! ADR's, so these pin the outcome, not the route.

use std::sync::{Arc, Mutex};

use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};
use std::collections::HashMap;

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d1";
const HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d2";
const PARTNER_A: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d3";
const PARTNER_B: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d4";
const STORED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d5";
const REASON_TOO_LONG: &str = "O motivo deve ter no máximo 200 caracteres.";

#[derive(Default)]
struct Stock {
    committed: Vec<Value>,
    refused: Vec<Value>,
}

async fn server(ledger: Shared) -> (super::Server, Arc<Mutex<Stock>>) {
    let stock = Arc::new(Mutex::new(Stock::default()));
    let writes = stock.clone();
    let server = server_with(move |resource| {
        write_api(resource, ledger)
            .route(
                "/stock-balances",
                get(|Query(query): Query<HashMap<String, String>>| async move {
                    let owner = query.get("owner_id").cloned();
                    let quantity = match owner.as_deref() {
                        Some(PARTNER_A) | Some(PARTNER_B) => 1_000_000_000,
                        _ => 0,
                    };
                    Json(json!({ "data": [{
                        "company_id": COMPANY, "product_id": PRODUCT, "product_name": "Milho",
                        "category": "grain", "subcategory": "corn", "unit": "kg",
                        "owner_id": owner, "owner_name": owner.as_ref().map(|_| "Parceiro"),
                        "harvest_id": HARVEST, "harvest_name": "Milho safrinha",
                        "quantity": quantity, "value": 0, "average_cost": null,
                        "negative": false,
                    }], "meta": { "page": 1, "per_page": 20, "total": 1 } }))
                }),
            )
            .route(
                "/movements",
                post(move |headers: HeaderMap, Json(body): Json<Value>| {
                    let stock = writes.clone();
                    async move {
                        let header = headers
                            .get("assistant-confirmation")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_owned();
                        let mut stock = stock.lock().unwrap();
                        if header.contains("item=0;") {
                            stock.refused.push(body);
                            return (
                                StatusCode::UNPROCESSABLE_ENTITY,
                                Json(json!({ "error": {
                                    "code": "insufficient_stock", "message": "Saldo insuficiente.",
                                } })),
                            )
                                .into_response();
                        }
                        stock.committed.push(body.clone());
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "data": { "id": STORED, "kind": body["kind"] },
                                "labels": {},
                                "negative_balances": [],
                            })),
                        )
                            .into_response()
                    }
                }),
            )
    })
    .await;
    (server, stock)
}

fn adjustment(owner: Option<&str>, direction: &str, reason: &str) -> Value {
    json!({ "operation_id": "inventory_movement_register", "body": {
        "kind": "adjustment", "direction": direction, "reason": reason,
        "occurred_at": "2026-09-29T12:00:00Z",
        "lines": [{ "product_id": PRODUCT, "owner_id": owner, "harvest_id": HARVEST, "quantity": 75_926_040 }],
    } })
}

async fn preview(server: &super::Server, items: Value) -> (bool, String) {
    server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": items }),
        )
        .await
}

fn not_ready(is_error: bool, text: &str) -> bool {
    if is_error {
        return true;
    }
    let shown: Value = serde_json::from_str(text).unwrap();
    shown["apply"].is_null()
}

#[tokio::test]
#[ignore = "S2 (ADR 0031 D4/D5): atomic batch and validate-only preview not built yet"]
async fn ac14_a_stock_batch_whose_first_item_fails_at_the_write_writes_nothing() {
    let ledger = Shared::default();
    let (server, stock) = server(ledger.clone()).await;
    let (is_error, text) = preview(
        &server,
        json!([
            adjustment(Some(PARTNER_A), "decrease", "Troca entre parceiros"),
            adjustment(Some(PARTNER_B), "increase", "Troca entre parceiros"),
        ]),
    )
    .await;
    assert!(!is_error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert!(!shown["apply"].is_null(), "{shown}");

    let (is_error, text) = server
        .call_as(FULL, "apply_confirmed", shown["apply"].clone())
        .await;

    assert!(!is_error, "{text}");
    let applied: Value = serde_json::from_str(&text).unwrap();
    let results = applied["items"].as_array().unwrap();
    assert!(
        results.iter().all(|result| result["status"] != "done"),
        "{applied}"
    );
    assert_eq!(results[0]["code"], "insufficient_stock", "{applied}");
    assert!(
        results[1]["message"]
            .as_str()
            .is_some_and(|message| message.starts_with("Não aplicado")),
        "{applied}"
    );
    assert!(stock.lock().unwrap().committed.is_empty(), "{applied}");
}

#[tokio::test]
#[ignore = "S2 (ADR 0031 D4/D5): atomic batch and validate-only preview not built yet"]
async fn ac21_a_movement_preview_with_a_reason_over_200_characters_is_not_ready_and_issues_no_token()
 {
    let ledger = Shared::default();
    let (server, stock) = server(ledger.clone()).await;
    let reason = "a".repeat(201);

    let (is_error, text) = preview(
        &server,
        json!([adjustment(Some(PARTNER_B), "increase", &reason)]),
    )
    .await;

    assert!(not_ready(is_error, &text), "{text}");
    assert!(text.contains(REASON_TOO_LONG), "{text}");
    assert!(ledger.lock().unwrap().previews.is_empty(), "{text}");
    assert!(stock.lock().unwrap().committed.is_empty());
}

#[tokio::test]
#[ignore = "S2 (ADR 0031 D4/D5): atomic batch and validate-only preview not built yet"]
async fn ac21_ac23_a_movement_preview_that_would_take_company_stock_below_zero_is_not_ready_and_issues_no_token()
 {
    let ledger = Shared::default();
    let (server, stock) = server(ledger.clone()).await;

    let (is_error, text) =
        preview(&server, json!([adjustment(None, "decrease", "Inventário")])).await;

    assert!(not_ready(is_error, &text), "{text}");
    assert!(
        text.contains("Saldo insuficiente no estoque da companhia."),
        "{text}"
    );
    assert!(ledger.lock().unwrap().previews.is_empty(), "{text}");
    assert!(stock.lock().unwrap().committed.is_empty());
}
