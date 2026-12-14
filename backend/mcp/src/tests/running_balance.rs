//! #111, Security F-5 (user, 2026-12-12): a lançamento's running balance (`balance_after`) never
//! reaches the assistant, at any depth of any answer, in every scope; the transaction list's
//! `period_balances` (opening and closing of each account) do. The API is faked.

use axum::Router;
use axum::extract::Path;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::{FULL, TOKEN, WRITER, fake_api, server_with};

const SCOPES: [&str; 3] = [TOKEN, WRITER, FULL];
const ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f1";

fn ledger(resource: String) -> Router {
    Router::new()
        .route(
            "/transactions",
            get(|| async {
                Json(json!({
                    "data": [
                        { "id": "t2", "origin": "manual", "title_id": null, "amount": 200, "direction": "out", "balance_after": 1_300 },
                        { "id": "t1", "origin": "manual", "title_id": null, "amount": 500, "direction": "in", "balance_after": 1_500 },
                    ],
                    "meta": { "page": 1, "per_page": 20, "total": 2 },
                    "period_balances": [
                        { "account_id": ACCOUNT, "account_name": "Caixa", "opening": 1_000, "closing": 1_300 },
                    ],
                }))
            }),
        )
        .route(
            "/transactions/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": { "id": id, "origin": "manual", "title_id": null, "amount": 200, "balance_after": 1_300 } }))
            }),
        )
        .route(
            "/accounts/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": {
                    "id": id, "name": "Caixa", "balance": 1_300,
                    "recent": [{ "id": "t2", "nested": { "lines": [{ "balance_after": 1_300 }] } }],
                } }))
            }),
        )
        .fallback_service(fake_api(resource))
}

async fn read(server: &super::Server, token: &str, arguments: Value) -> (bool, Value) {
    let (error, text) = server.call_as(token, "read", arguments).await;
    (
        error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

#[tokio::test]
async fn no_answer_carries_a_running_balance_at_any_depth_in_any_scope() {
    let server = server_with(ledger).await;
    for token in SCOPES {
        for arguments in [
            json!({ "operation_id": "finance_transaction_list" }),
            json!({ "operation_id": "finance_transaction_get", "path": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000f2" } }),
            json!({ "operation_id": "finance_account_get", "path": { "id": ACCOUNT } }),
        ] {
            let (error, answer) = read(&server, token, arguments.clone()).await;
            assert!(!error, "{token} {arguments} {answer}");
            assert!(
                !answer.to_string().contains("balance_after"),
                "{token} {arguments} {answer}"
            );
            assert!(answer["data"].is_object() || answer["data"].is_array());
        }
    }
}

#[tokio::test]
async fn the_transaction_list_keeps_each_account_s_opening_and_closing_balance() {
    let server = server_with(ledger).await;
    for token in SCOPES {
        let (error, answer) = read(
            &server,
            token,
            json!({ "operation_id": "finance_transaction_list" }),
        )
        .await;
        assert!(!error, "{token} {answer}");
        assert_eq!(
            answer["period_balances"],
            json!([{ "account_id": ACCOUNT, "account_name": "Caixa", "opening": 1_000, "closing": 1_300 }]),
            "{token}"
        );
        assert_eq!(answer["data"][0]["amount"], 200, "{token}");
        assert_eq!(answer["data"].as_array().unwrap().len(), 2, "{token}");
    }
}
