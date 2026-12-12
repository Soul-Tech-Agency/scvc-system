//! QA [Backend] of #111 F-5 (user, 2026-12-12): no `balance_after` reaches the assistant through
//! a confirmed write either. The API is faked.

use std::sync::Arc;

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{FULL, server_with};

const ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000020";
const OTHER_ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000021";

fn side(id: &str, direction: &str, balance_after: i64) -> Value {
    json!({
        "id": id, "direction": direction, "amount": 1_000, "balance_after": balance_after,
        "counterpart": { "balance_after": balance_after, "name": "Banco" },
    })
}

#[tokio::test]
async fn a_confirmed_transfer_answers_without_the_running_balance_of_either_side() {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        write_api(resource, shared)
            .route(
                "/accounts/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": "Banco A", "balance": 500_000 } }))
                }),
            )
            .route(
                "/accounts/{id}/transfer",
                post(|Path(_id): Path<String>| async move {
                    (
                        StatusCode::CREATED,
                        Json(json!({ "data": {
                            "outgoing": side("0190a8a8-7b1c-7c3e-8f00-0000000000a1", "out", 499_000),
                            "incoming": side("0190a8a8-7b1c-7c3e-8f00-0000000000a2", "in", 501_000),
                        } })),
                    )
                }),
            )
    })
    .await;
    let transfer = json!({
        "operation_id": "finance_account_transfer",
        "path_params": { "id": ACCOUNT },
        "body": {
            "to_account_id": OTHER_ACCOUNT, "amount": 1000,
            "occurred_on": "2026-10-28", "description": "Ajuste",
        },
    });
    let (error, text) = server
        .call_as(FULL, "preview_write", json!({ "items": [transfer] }))
        .await;
    assert!(!error, "{text}");
    let shown: Value = serde_json::from_str(&text).unwrap();
    assert!(!text.contains("balance_after"), "{text}");

    let (error, text) = server
        .call_as(FULL, "apply_confirmed", shown["apply"].clone())
        .await;
    assert!(!error, "{text}");
    assert!(!text.contains("balance_after"), "{text}");
    let done: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(done["items"][0]["status"], "done", "{text}");
    assert_eq!(done["items"][0]["data"]["outgoing"]["amount"], 1_000);
    assert_eq!(done["items"][0]["data"]["incoming"]["direction"], "in");
}
