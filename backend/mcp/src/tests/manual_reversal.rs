//! ADR 0032 D6/D10 (manual movement reversal): `inventory_movement_reverse`
//! stays one `write`; its preview shows the original movement and the neutral
//! note; a reversal that would take a partner below zero fails with the
//! "estorne pela tela" hint, because the assistant cannot confirm it.

use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const EXIT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f1";
const INCREASE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f2";
const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f3";
const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f4";
const NOTE: &str = "Desfaz o movimento no estoque (lança o movimento inverso)";
const ON_SCREEN: &str = "Este estorno deixa o saldo do parceiro negativo e precisa da confirmação de quem vê o saldo. Estorne pela tela do movimento, que mostra o saldo e pede a confirmação.";
const NEGATIVE: &str =
    "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";

type Sent = Arc<Mutex<Vec<(String, Value)>>>;

fn movement(id: &str) -> Value {
    json!({ "data": {
        "id": id, "kind": if id == EXIT { "exit" } else { "adjustment" }, "origin": "manual",
        "reason": null, "reversed_by_id": null,
        "lines": [{ "product_id": PRODUCT, "product_name": "Score Flexi", "owner_id": if id == EXIT { Value::Null } else { json!(PARTNER) },
                    "quantity": if id == EXIT { -10_000 } else { 75_926_040 }, "cost": if id == EXIT { -274_017 } else { 0 } }],
    } })
}

fn reversed(id: &str, body: &Value) -> Response {
    if id == INCREASE && body["confirm_negative_balance"] != true {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": {
                "code": "negative_balance_unconfirmed", "message": NEGATIVE, "field": "lines.0.quantity",
                "balance": { "index": 0, "line": 0, "product_id": PRODUCT, "owner_id": PARTNER, "harvest_id": null,
                             "unit": "kilogram", "current": 36_867_560, "resulting": -39_058_480 },
            } })),
        )
            .into_response();
    }
    Json(json!({ "data": { "id": id, "reversed_by_id": EXIT }, "negative_balances": [] }))
        .into_response()
}

async fn server() -> (super::Server, Sent) {
    let sent = Sent::default();
    let reverses = sent.clone();
    let server = server_with(move |resource| {
        write_api(resource, Shared::default())
            .route(
                "/movements/{id}",
                get(|Path(id): Path<String>| async move { Json(movement(&id)) }),
            )
            .route(
                "/movements/{id}/reverse",
                post(move |Path(id): Path<String>, body: String| {
                    let sent = reverses.clone();
                    async move {
                        let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                        sent.lock().unwrap().push((id.clone(), body.clone()));
                        reversed(&id, &body)
                    }
                }),
            )
    })
    .await;
    (server, sent)
}

async fn preview(server: &super::Server, id: &str, body: Value) -> Value {
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [
                { "operation_id": "inventory_movement_reverse", "path_params": { "id": id }, "body": body },
            ] }),
        )
        .await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

async fn apply(server: &super::Server, shown: &Value) -> Value {
    let (is_error, text) = server
        .call_as(FULL, "apply_confirmed", shown["apply"].clone())
        .await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

#[tokio::test]
async fn d10_the_reverse_preview_shows_the_original_and_the_neutral_note() {
    let (server, _) = server().await;

    let shown = preview(
        &server,
        EXIT,
        json!({ "reason": "Uso vai pelas aplicações" }),
    )
    .await;

    let lines: Vec<&str> = shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(lines.contains(&NOTE), "{shown}");
    assert!(
        !lines.iter().any(|line| line.contains("Desfaz a entrada")),
        "{shown}"
    );
    assert_eq!(
        shown["items"][0]["before"]["lines"][0]["product_name"], "Score Flexi",
        "{shown}"
    );
    assert!(!shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn d6_a_reversal_that_needs_the_negative_confirmation_fails_with_the_screen_hint() {
    let (server, sent) = server().await;
    let shown = preview(
        &server,
        INCREASE,
        json!({ "confirm_negative_balance": true }),
    )
    .await;

    let answer = apply(&server, &shown).await;

    let item = &answer["items"][0];
    assert_eq!(item["status"], "failed", "{answer}");
    assert_eq!(item["code"], "negative_balance_unconfirmed", "{answer}");
    assert_eq!(item["message"], NEGATIVE, "{answer}");
    assert_eq!(item["hint"], ON_SCREEN, "{answer}");
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].1.get("confirm_negative_balance").is_none(),
        "the assistant's flag never reaches the API: {:?}",
        sent[0].1
    );
}
