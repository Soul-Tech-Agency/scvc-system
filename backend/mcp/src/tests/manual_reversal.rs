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
const RECEIVED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f5";
const BOUGHT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f6";
const GRAIN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f8";
const WHOLE: &str = "Desfaz a compra inteira: tudo o que ela trouxe sai do estoque, e a conta a pagar fica “Estornada”.";
const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f3";
const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f4";
const NOTE: &str = "Desfaz o movimento no estoque (lança o movimento inverso)";
const ON_SCREEN: &str = "Este estorno deixa o saldo do parceiro negativo e precisa da confirmação de quem vê o saldo. Estorne pela tela do movimento, que mostra o saldo e pede a confirmação.";
const NEGATIVE: &str =
    "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";

type Sent = Arc<Mutex<Vec<(String, Value)>>>;

fn movement(id: &str) -> Value {
    if id == GRAIN {
        return json!({ "data": {
            "id": id, "kind": "transfer", "transfer_purpose": "purchase", "origin": "purchase",
            "reason": null, "reversed_by_id": null,
            "lines": [{ "product_id": PRODUCT, "product_name": "Milho", "owner_id": PARTNER,
                        "quantity": -10_000, "cost": 0 }],
        } });
    }
    if id == RECEIVED || id == BOUGHT {
        return json!({ "data": {
            "id": id, "kind": "entry", "origin": "input_purchase", "reason": null,
            "input_receipt_id": (id == RECEIVED).then_some(PARTNER), "reversed_by_id": null,
            "lines": [{ "product_id": PRODUCT, "product_name": "Score Flexi", "owner_id": null,
                        "quantity": 10_000, "cost": 261_543 }],
        } });
    }
    json!({ "data": {
        "id": id, "kind": if id == EXIT { "exit" } else { "adjustment" }, "origin": "manual",
        "reason": null, "reversed_by_id": null,
        "lines": [{ "product_id": PRODUCT, "product_name": "Score Flexi", "owner_id": if id == EXIT { Value::Null } else { json!(PARTNER) },
                    "quantity": if id == EXIT { -10_000 } else { 48_315_620 }, "cost": if id == EXIT { -261_543 } else { 0 } }],
    } })
}

fn reversed(id: &str, body: &Value) -> Response {
    if id == INCREASE && body["confirm_negative_balance"] != true {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": {
                "code": "negative_balance_unconfirmed", "message": NEGATIVE, "field": "lines.0.quantity",
                "balance": { "index": 0, "line": 0, "product_id": PRODUCT, "owner_id": PARTNER, "harvest_id": null,
                             "unit": "kilogram", "current": 21_902_960, "resulting": -26_412_660 },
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

fn lines_of(shown: &Value) -> Vec<&str> {
    shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

#[tokio::test]
async fn undoing_an_input_purchase_says_that_the_whole_goes_and_sends_its_reason() {
    for entry in [BOUGHT, RECEIVED] {
        let (server, sent) = server().await;

        let shown = preview(&server, entry, json!({ "reason": "Compra em dobro" })).await;
        let answer = apply(&server, &shown).await;

        let lines = lines_of(&shown);
        assert!(lines.contains(&WHOLE), "{shown}");
        assert!(lines.contains(&"Motivo: “Compra em dobro”"), "{shown}");
        assert_eq!(answer["items"][0]["status"], "done", "{answer}");
        assert_eq!(
            *sent.lock().unwrap(),
            [(entry.to_owned(), json!({ "reason": "Compra em dobro" }))]
        );
    }
}

#[tokio::test]
async fn undoing_an_input_purchase_without_a_reason_asks_for_it() {
    let (server, sent) = server().await;

    for body in [
        json!({}),
        json!({ "reason": null }),
        json!({ "reason": "  " }),
    ] {
        let shown = preview(&server, BOUGHT, body).await;

        let item = &shown["items"][0];
        assert!(lines_of(&shown).contains(&WHOLE), "{shown}");
        assert_eq!(item["ready"], false, "{shown}");
        assert_eq!(item["check"]["code"], "reason_required", "{shown}");
        assert_eq!(
            item["check"]["message"], "Informe o motivo do estorno.",
            "{shown}"
        );
        assert!(shown["apply"].is_null(), "{shown}");
    }
    assert!(sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn undoing_a_grain_purchase_asks_for_its_reason_and_shows_it() {
    let (server, sent) = server().await;

    let asked = preview(&server, GRAIN, json!({ "reason": " " })).await;
    let shown = preview(&server, GRAIN, json!({ "reason": "Compra em dobro" })).await;
    apply(&server, &shown).await;

    assert_eq!(
        asked["items"][0]["check"],
        json!({
            "code": "reason_required",
            "message": "Informe o motivo do estorno.",
            "hint": "Pergunte o motivo ao membro e envie em reason. Nunca invente um.",
        })
    );
    assert!(asked["apply"].is_null(), "{asked}");
    let lines = lines_of(&shown);
    assert!(lines.contains(&"Motivo: “Compra em dobro”"), "{shown}");
    assert!(!lines.contains(&WHOLE), "{shown}");
    assert_eq!(
        *sent.lock().unwrap(),
        [(GRAIN.to_owned(), json!({ "reason": "Compra em dobro" }))]
    );
}

#[tokio::test]
async fn undoing_any_other_movement_names_no_purchase_and_asks_no_reason() {
    let (server, _) = server().await;

    let shown = preview(&server, EXIT, json!({})).await;

    assert!(!lines_of(&shown).contains(&WHOLE), "{shown}");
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
