//! #82 S2 (ADR 0031 D4, D5, D8): the stock movements of an assistant preview
//! are checked by `POST /movements/batch/preview` before any token, and travel
//! as one `POST /movements/batch` write, all or nothing. The fake API decides
//! by product id what each route answers.

use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d1";
const HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d2";
const PARTNER_A: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d3";
const PARTNER_B: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d4";
const STORED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d5";
const REFUSED_AT_WRITE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e1";
const HIDDEN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e2";
const CONTENDED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e3";
const BROKEN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e4";
const MOVED_AFTER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e5";
const PREVIEW_DOWN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e6";
const WRITTEN_BEFORE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e8";
const REFUSED_BEFORE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e9";
const EMPTY: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d8";
const UNREADABLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d9";
const UNKNOWN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000ea";
/// A product whose name read fails (Peneira N-1).
const UNNAMED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e7";
const QUANTITY: i64 = 48_315_620;
const CURRENT: i64 = -1_000_000;
const REASON_TOO_LONG: &str = "O motivo deve ter no máximo 10.000 caracteres.";
const CONTENTION: &str =
    "Outra operação está usando estes saldos agora. Tente de novo em instantes.";

#[derive(Default)]
struct Stock {
    previews: Vec<Value>,
    batches: Vec<(String, Value)>,
    singles: Vec<Value>,
    /// The product and harvest name reads, by path (Peneira N-2).
    reads: Vec<String>,
    /// `GET /finance/settings`'s data (ADR 0039 D7); `None` answers 500.
    settings: Option<Value>,
    settings_reads: usize,
}

type State = Arc<Mutex<Stock>>;

fn error(status: StatusCode, error: Value) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

fn product_of(body: &Value) -> String {
    body["movements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|movement| movement["lines"][0]["product_id"].as_str())
        .find(|product| *product != PRODUCT)
        .unwrap_or(PRODUCT)
        .to_owned()
}

fn decreases(movement: &Value) -> bool {
    match movement["kind"].as_str() {
        Some("adjustment") => movement["direction"] == "decrease",
        Some("exit" | "loss" | "transfer") => true,
        _ => false,
    }
}

/// The preview's answer, as the API's would be: a long reason or a decrease
/// of the company's stock is refused with the item's index; a decrease of
/// partner A ends below zero and asks for the confirmation when unflagged.
fn previewed(body: &Value) -> Response {
    let movements = body["movements"].as_array().cloned().unwrap_or_default();
    match product_of(body).as_str() {
        CONTENDED => {
            return error(
                StatusCode::CONFLICT,
                json!({ "code": "contention", "message": CONTENTION }),
            );
        }
        PREVIEW_DOWN => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        HIDDEN => {
            return Json(json!({ "data": { "balance_checked": false, "balances": [], "negative_balances": [] } }))
                .into_response();
        }
        _ => {}
    }
    for (index, movement) in movements.iter().enumerate() {
        if movement["reason"]
            .as_str()
            .is_some_and(|reason| reason.chars().count() > 10_000)
        {
            return error(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "code": "invalid", "message": REASON_TOO_LONG, "field": "reason", "index": index }),
            );
        }
        if decreases(movement) && movement["lines"][0]["owner_id"].is_null() {
            return error(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({
                    "code": "insufficient_stock", "message": "Saldo insuficiente no estoque da companhia.",
                    "field": "lines.0.quantity", "index": index,
                    "balance": {
                        "index": index, "line": 0, "product_id": PRODUCT, "owner_id": null,
                        "harvest_id": HARVEST, "unit": "kilogram", "current": 0, "resulting": -QUANTITY,
                    },
                }),
            );
        }
    }
    let negatives: Vec<Value> = movements
        .iter()
        .enumerate()
        .filter(|(_, movement)| {
            decreases(movement) && movement["lines"][0]["owner_id"] == PARTNER_A
        })
        .map(|(index, movement)| {
            json!({
                "index": index, "line": 0, "product_id": PRODUCT, "owner_id": PARTNER_A,
                "harvest_id": HARVEST, "unit": "kilogram",
                "current": CURRENT, "resulting": CURRENT - QUANTITY,
                "confirmation_required": movement["confirm_negative_balance"] != true,
            })
        })
        .collect();
    let balances: Vec<Value> = movements
        .iter()
        .enumerate()
        .filter(|(_, movement)| decreases(movement))
        .map(|(index, movement)| {
            let owner = movement["lines"][0]["owner_id"].clone();
            let current = if owner == PARTNER_A {
                CURRENT
            } else {
                100_000_000
            };
            json!({
                "index": index, "line": 0, "product_id": movement["lines"][0]["product_id"],
                "owner_id": owner, "harvest_id": HARVEST, "unit": "kilogram",
                "current": current, "resulting": current - QUANTITY,
                "below_zero": current - QUANTITY < 0,
            })
        })
        .collect();
    Json(json!({ "data": {
        "balance_checked": true, "balances": balances, "negative_balances": negatives,
    } }))
    .into_response()
}

fn written(header: &str, body: &Value) -> Response {
    if !header.contains("item=0;") {
        return error(
            StatusCode::FORBIDDEN,
            json!({ "code": "forbidden", "message": "Você não tem permissão para isso." }),
        );
    }
    let movements = body["movements"].as_array().cloned().unwrap_or_default();
    match product_of(body).as_str() {
        REFUSED_AT_WRITE => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "code": "insufficient_stock", "message": "Saldo insuficiente.", "field": "lines.0.quantity", "index": 0 }),
        ),
        MOVED_AFTER => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "code": "negative_balance_unconfirmed", "message": "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.", "field": "lines.0.quantity", "index": 1 }),
        ),
        CONTENDED => error(
            StatusCode::CONFLICT,
            json!({ "code": "contention", "message": CONTENTION }),
        ),
        BROKEN => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        WRITTEN_BEFORE => (StatusCode::CREATED, Json(json!({}))).into_response(),
        EMPTY => StatusCode::NO_CONTENT.into_response(),
        UNREADABLE => (StatusCode::CREATED, "<html>").into_response(),
        REFUSED_BEFORE => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "code": "insufficient_stock", "message": "Saldo insuficiente." }),
        ),
        UNKNOWN => error(
            StatusCode::NOT_FOUND,
            json!({ "code": "confirmation_unknown", "message": "Registro não encontrado." }),
        ),
        _ => (
            StatusCode::CREATED,
            Json(json!({
                "data": movements.iter().map(|movement| json!({ "id": STORED, "kind": movement["kind"] })).collect::<Vec<_>>(),
                "negative_balances": [],
            })),
        )
            .into_response(),
    }
}

async fn server(ledger: Shared) -> (super::Server, State) {
    let state = State::default();
    let previews = state.clone();
    let batches = state.clone();
    let singles = state.clone();
    let product_reads = state.clone();
    let harvest_reads = state.clone();
    let settings = state.clone();
    let server = server_with(move |resource| {
        write_api(resource, ledger)
            .route(
                "/movements/batch/preview",
                post(move |Json(body): Json<Value>| {
                    let state = previews.clone();
                    async move {
                        state.lock().unwrap().previews.push(body.clone());
                        previewed(&body)
                    }
                }),
            )
            .route(
                "/movements/batch",
                post(move |headers: HeaderMap, Json(body): Json<Value>| {
                    let state = batches.clone();
                    async move {
                        let header = headers
                            .get("assistant-confirmation")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_owned();
                        state
                            .lock()
                            .unwrap()
                            .batches
                            .push((header.clone(), body.clone()));
                        written(&header, &body)
                    }
                }),
            )
            .route(
                "/movements",
                post(move |Json(body): Json<Value>| {
                    let state = singles.clone();
                    async move {
                        state.lock().unwrap().singles.push(body);
                        (
                            StatusCode::CREATED,
                            Json(json!({ "data": { "id": STORED } })),
                        )
                    }
                }),
            )
            .route(
                "/products/{id}",
                get(move |Path(id): Path<String>| {
                    let state = product_reads.clone();
                    async move {
                        state.lock().unwrap().reads.push(format!("/products/{id}"));
                        if id == UNNAMED {
                            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                        }
                        Json(json!({ "data": { "id": id, "name": "Milho", "unit": "kilogram" } }))
                            .into_response()
                    }
                }),
            )
            .route(
                "/finance/settings",
                get(move || {
                    let state = settings.clone();
                    async move {
                        let mut state = state.lock().unwrap();
                        state.settings_reads += 1;
                        match state.settings.clone() {
                            Some(data) => Json(json!({ "data": data })).into_response(),
                            None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                        }
                    }
                }),
            )
            .route(
                "/harvests/{id}",
                get(move |Path(id): Path<String>| {
                    let state = harvest_reads.clone();
                    async move {
                        state.lock().unwrap().reads.push(format!("/harvests/{id}"));
                        Json(json!({ "data": { "id": id, "name": "Milho safrinha" } }))
                    }
                }),
            )
    })
    .await;
    (server, state)
}

fn adjustment(owner: Option<&str>, direction: &str, product: &str) -> Value {
    json!({ "operation_id": "inventory_movement_register", "body": {
        "kind": "adjustment", "direction": direction, "reason": "Troca entre parceiros",
        "occurred_at": "2026-09-15T12:00:00Z",
        "lines": [{ "product_id": product, "owner_id": owner, "harvest_id": HARVEST, "quantity": QUANTITY }],
    } })
}

fn correction(from: &str, to: &str, product: &str) -> Value {
    json!({ "operation_id": "inventory_movement_register", "body": {
        "kind": "transfer", "transfer_purpose": "correction",
        "occurred_at": "2026-09-15T12:00:00Z",
        "lines": [
            { "product_id": product, "owner_id": from, "harvest_id": HARVEST, "quantity": QUANTITY },
            { "product_id": product, "owner_id": to, "harvest_id": HARVEST, "quantity": QUANTITY },
        ],
    } })
}

fn with_flag(mut item: Value) -> Value {
    item["body"]["confirm_negative_balance"] = json!(true);
    item
}

async fn preview(server: &super::Server, items: Value) -> (bool, Value, String) {
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": items }),
        )
        .await;
    let shown = serde_json::from_str(&text).unwrap_or(Value::Null);
    (is_error, shown, text)
}

async fn ready(server: &super::Server, items: Value) -> Value {
    let (is_error, shown, text) = preview(server, items).await;
    assert!(!is_error, "{text}");
    assert!(!shown["apply"].is_null(), "{shown}");
    shown
}

async fn apply(server: &super::Server, apply: &Value) -> Value {
    let (is_error, text) = server.call_as(FULL, "apply_confirmed", apply.clone()).await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn lines(shown: &Value, index: usize) -> Vec<String> {
    shown["items"][index]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn the_batch(shown: &Value) -> Value {
    let items = shown["apply"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{shown}");
    assert_eq!(items[0]["method"], "POST", "{shown}");
    assert_eq!(items[0]["path"], "/movements/batch", "{shown}");
    items[0]["body"].clone()
}

#[tokio::test]
async fn ac14_i4_a_stock_batch_travels_as_one_write_and_a_refused_batch_writes_nothing() {
    let (server, stock) = server(Shared::default()).await;
    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "increase", REFUSED_AT_WRITE),
            adjustment(Some(PARTNER_B), "increase", REFUSED_AT_WRITE),
        ]),
    )
    .await;
    assert_eq!(the_batch(&shown)["movements"].as_array().unwrap().len(), 2);

    let applied = apply(&server, &shown["apply"]).await;

    let items = applied["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{applied}");
    assert_eq!(items[0]["status"], "failed", "{applied}");
    assert_eq!(items[0]["code"], "insufficient_stock", "{applied}");
    assert_eq!(items[1]["status"], "failed", "{applied}");
    assert_eq!(
        items[1]["message"], "Não aplicado: o lote foi desfeito porque o item 0 falhou.",
        "{applied}"
    );
    let stock = stock.lock().unwrap();
    assert_eq!(stock.batches.len(), 1);
    assert!(stock.singles.is_empty());
}

#[tokio::test]
async fn ac14_a_confirmed_stock_batch_answers_each_movement_done() {
    let (server, stock) = server(Shared::default()).await;
    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "increase", PRODUCT),
            correction(PARTNER_A, PARTNER_B, PRODUCT),
        ]),
    )
    .await;

    let applied = apply(&server, &shown["apply"]).await;

    let items = applied["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{applied}");
    for (index, item) in items.iter().enumerate() {
        assert_eq!(item["index"], index, "{applied}");
        assert_eq!(item["status"], "done", "{applied}");
    }
    assert_eq!(items[1]["data"]["kind"], "transfer", "{applied}");
    assert!(stock.lock().unwrap().singles.is_empty());
}

#[tokio::test]
async fn ac16_a_preview_mixing_stock_movements_with_another_operation_is_refused() {
    let ledger = Shared::default();
    let (server, stock) = server(ledger.clone()).await;

    let (is_error, _, text) = preview(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "increase", PRODUCT),
            { "operation_id": "party_partner_register", "body": { "name": "Produtor", "person_kind": "individual", "types": ["producer"] } },
        ]),
    )
    .await;

    assert!(is_error, "{text}");
    assert!(
        text.contains(
            "Movimentos de estoque vão numa prévia só deles. Separe os outros lançamentos."
        ),
        "{text}"
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
    assert!(stock.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn i4_a_batch_register_item_is_not_previewed_directly() {
    let ledger = Shared::default();
    let (server, _) = server(ledger.clone()).await;

    let (is_error, _, text) = preview(
        &server,
        json!([{ "operation_id": "inventory_movement_batch_register", "body": { "movements": [] } }]),
    )
    .await;

    assert!(is_error, "{text}");
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn i4_an_apply_that_sends_a_stock_movement_on_its_own_is_refused_whole() {
    let (server, stock) = server(Shared::default()).await;
    let forged = json!({
        "company_id": COMPANY, "confirmation": "scc_test",
        "items": [{ "method": "POST", "path": "/movements", "body": {}, "summary": ["x"] }],
    });

    let (is_error, text) = server.call_as(FULL, "apply_confirmed", forged).await;

    assert!(is_error, "{text}");
    assert!(stock.lock().unwrap().singles.is_empty());
}

#[tokio::test]
async fn ac21_a_reason_over_10_000_characters_makes_the_preview_not_ready_without_a_token() {
    let ledger = Shared::default();
    let (server, _) = server(ledger.clone()).await;
    let mut long = adjustment(Some(PARTNER_B), "increase", PRODUCT);
    long["body"]["reason"] = json!("a".repeat(10_001));

    let (is_error, shown, text) = preview(
        &server,
        json!([adjustment(Some(PARTNER_B), "increase", PRODUCT), long]),
    )
    .await;

    assert!(!is_error, "{text}");
    assert!(shown["apply"].is_null(), "{shown}");
    assert_eq!(shown["items"][1]["ready"], false, "{shown}");
    assert_eq!(shown["items"][1]["check"]["code"], "invalid", "{shown}");
    assert_eq!(
        shown["items"][1]["check"]["message"], REASON_TOO_LONG,
        "{shown}"
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn ac23_a_decrease_of_the_company_stock_makes_the_preview_not_ready_without_a_token() {
    let ledger = Shared::default();
    let (server, _) = server(ledger.clone()).await;

    let (is_error, shown, text) = preview(
        &server,
        json!([with_flag(adjustment(None, "decrease", PRODUCT))]),
    )
    .await;

    assert!(!is_error, "{text}");
    assert!(shown["apply"].is_null(), "{shown}");
    assert_eq!(
        shown["items"][0]["check"]["code"], "insufficient_stock",
        "{shown}"
    );
    assert_eq!(
        shown["items"][0]["check"]["message"], "Saldo insuficiente no estoque da companhia.",
        "{shown}"
    );
    assert_eq!(
        shown["items"][0]["check"]["balance"]["current"], 0,
        "{shown}"
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn ac22_the_preview_drops_the_models_flag_and_confirms_only_the_negatives_it_shows() {
    let (server, stock) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([
            with_flag(adjustment(Some(PARTNER_B), "increase", PRODUCT)),
            correction(PARTNER_A, PARTNER_B, PRODUCT),
        ]),
    )
    .await;

    let sent = stock.lock().unwrap().previews[0].clone();
    assert!(
        sent["movements"][0]
            .get("confirm_negative_balance")
            .is_none(),
        "{sent}"
    );
    let batch = the_batch(&shown);
    assert!(
        batch["movements"][0]
            .get("confirm_negative_balance")
            .is_none(),
        "{batch}"
    );
    assert_eq!(
        batch["movements"][1]["confirm_negative_balance"], true,
        "{batch}"
    );
    assert!(
        lines(&shown, 1).contains(&"Saldo negativo: este lançamento deixa o saldo de X em Milho, safra Milho safrinha, em -49.315,62 kg (hoje: -1.000,00 kg). Ao confirmar, ele é lançado mesmo assim.".to_owned()),
        "{shown}"
    );
    assert!(
        !lines(&shown, 0)
            .iter()
            .any(|line| line.contains("Saldo negativo")),
        "{shown}"
    );
}

#[tokio::test]
async fn ac24a_a_member_who_cannot_read_balances_gets_the_line_and_no_flag() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([with_flag(correction(PARTNER_A, PARTNER_B, HIDDEN))]),
    )
    .await;

    assert!(
        lines(&shown, 0).contains(&"Não foi possível conferir o saldo de X com a sua permissão. Se o lançamento deixar o saldo negativo, ele não será lançado.".to_owned()),
        "{shown}"
    );
    assert!(
        the_batch(&shown)["movements"][0]
            .get("confirm_negative_balance")
            .is_none()
    );
}

#[tokio::test]
async fn contention_makes_the_preview_not_ready_without_a_token() {
    let ledger = Shared::default();
    let (server, _) = server(ledger.clone()).await;

    let (is_error, shown, text) = preview(
        &server,
        json!([adjustment(Some(PARTNER_B), "increase", CONTENDED)]),
    )
    .await;

    assert!(!is_error, "{text}");
    assert!(shown["apply"].is_null(), "{shown}");
    assert_eq!(
        shown["items"][0]["check"]["message"],
        "Outra operação estava usando os saldos. Gere uma nova prévia e confirme de novo.",
        "{shown}"
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn contention_at_the_apply_rejects_the_whole_batch() {
    let (server, _) = server(Shared::default()).await;
    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "increase", PRODUCT),
            adjustment(Some(PARTNER_B), "increase", PRODUCT),
        ]),
    )
    .await;
    let mut contended = shown["apply"].clone();
    contended["items"][0]["body"]["movements"][0]["lines"][0]["product_id"] = json!(CONTENDED);

    let applied = apply(&server, &contended).await;

    let items = applied["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{applied}");
    for item in items {
        assert_eq!(item["status"], "failed", "{applied}");
        assert_eq!(item["code"], "contention", "{applied}");
        assert_eq!(
            item["message"],
            "Outra operação estava usando os saldos. Gere uma nova prévia e confirme de novo.",
            "{applied}"
        );
    }
}

#[tokio::test]
async fn ac18_a_server_error_at_the_apply_reports_the_whole_batch_unconfirmed() {
    let (server, _) = server(Shared::default()).await;
    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "increase", BROKEN),
            adjustment(Some(PARTNER_B), "increase", BROKEN),
        ]),
    )
    .await;

    let applied = apply(&server, &shown["apply"]).await;

    let items = applied["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{applied}");
    for item in items {
        assert_eq!(item["status"], "unconfirmed", "{applied}");
        assert_eq!(
            item["message"], "Não confirmado; confira na tela.",
            "{applied}"
        );
    }
}

#[tokio::test]
async fn a_stock_batch_sent_again_answers_every_movement_alike() {
    for (product, expected) in [
        (
            WRITTEN_BEFORE,
            json!({ "status": "done", "data": null, "message": "Já gravado." }),
        ),
        (
            EMPTY,
            json!({ "status": "done", "data": null, "message": "Já gravado." }),
        ),
        (
            UNREADABLE,
            json!({ "status": "unconfirmed", "message": "Não confirmado; confira na tela." }),
        ),
        (
            REFUSED_BEFORE,
            json!({ "status": "failed", "code": "insufficient_stock", "message": "Saldo insuficiente." }),
        ),
        (
            UNKNOWN,
            json!({ "status": "unconfirmed", "message": "Não confirmado; confira na tela." }),
        ),
    ] {
        let (server, _) = server(Shared::default()).await;
        let shown = ready(
            &server,
            json!([
                adjustment(Some(PARTNER_B), "increase", product),
                adjustment(Some(PARTNER_B), "increase", product),
            ]),
        )
        .await;

        let applied = apply(&server, &shown["apply"]).await;

        for index in 0..2 {
            let mut item = expected.clone();
            item["index"] = json!(index);
            assert_eq!(applied["items"][index], item, "{applied}");
        }
    }
}

#[tokio::test]
async fn ac24_a_balance_that_moved_after_the_preview_rejects_the_batch_with_a_new_preview_hint() {
    let (server, _) = server(Shared::default()).await;
    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "increase", MOVED_AFTER),
            adjustment(Some(PARTNER_B), "increase", MOVED_AFTER),
        ]),
    )
    .await;

    let applied = apply(&server, &shown["apply"]).await;

    let items = applied["items"].as_array().unwrap();
    assert_eq!(
        items[1]["code"], "negative_balance_unconfirmed",
        "{applied}"
    );
    assert_eq!(
        items[1]["hint"], "Os saldos mudaram. Gere uma nova prévia.",
        "{applied}"
    );
    assert_eq!(
        items[0]["message"], "Não aplicado: o lote foi desfeito porque o item 1 falhou.",
        "{applied}"
    );
}

#[tokio::test]
async fn ac20_a_decrease_and_an_increase_of_the_same_quantity_get_the_swap_hint() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_A), "decrease", PRODUCT),
            adjustment(Some(PARTNER_B), "increase", PRODUCT),
        ]),
    )
    .await;

    let all: Vec<String> = (0..2).flat_map(|index| lines(&shown, index)).collect();
    assert!(
        all.contains(&"Isso parece uma troca entre parceiros. Uma transferência de correção registra a troca num só movimento.".to_owned()),
        "{shown}"
    );
}

#[tokio::test]
async fn ac19_a_batch_without_stock_movements_is_unchanged() {
    let (server, stock) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([{ "operation_id": "party_partner_register", "body": { "name": "Produtor", "person_kind": "individual", "types": ["producer"] } }]),
    )
    .await;

    assert_eq!(shown["apply"]["items"][0]["path"], "/partners", "{shown}");
    assert!(stock.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_preview_route_that_fails_makes_the_preview_not_ready_without_a_token() {
    let ledger = Shared::default();
    let (server, _) = server(ledger.clone()).await;

    let (is_error, shown, text) = preview(
        &server,
        json!([adjustment(Some(PARTNER_B), "increase", PREVIEW_DOWN)]),
    )
    .await;

    assert!(!is_error, "{text}");
    assert!(shown["apply"].is_null(), "{shown}");
    assert_eq!(
        shown["items"][0]["check"]["message"],
        "Não foi possível conferir os movimentos agora. Tente de novo em instantes.",
        "{shown}"
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn ac22_every_line_that_takes_from_a_balance_shows_current_and_resulting() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "decrease", PRODUCT),
            correction(PARTNER_A, PARTNER_B, PRODUCT),
        ]),
    )
    .await;

    assert!(
        lines(&shown, 0).contains(
            &"Saldo de X em Milho, safra Milho safrinha: 100.000,00 kg → 51.684,38 kg.".to_owned()
        ),
        "{shown}"
    );
    assert!(
        !lines(&shown, 0)
            .iter()
            .any(|line| line.contains("Saldo negativo")),
        "{shown}"
    );
    let second = lines(&shown, 1);
    assert_eq!(
        second.iter().filter(|line| line.contains("Saldo")).count(),
        1,
        "{shown}"
    );
    assert!(
        second.iter().any(|line| line.starts_with("Saldo negativo")),
        "{shown}"
    );
    assert!(
        the_batch(&shown)["movements"][0]
            .get("confirm_negative_balance")
            .is_none()
    );
}

#[tokio::test]
async fn n1_a_taking_line_whose_name_cannot_be_read_is_still_shown_with_its_id() {
    let (server, _) = server(Shared::default()).await;
    let shown = ready(
        &server,
        json!([adjustment(Some(PARTNER_B), "decrease", UNNAMED)]),
    )
    .await;

    assert!(
        lines(&shown, 0).contains(&format!(
            "Saldo de X em {UNNAMED} (nome não disponível), safra Milho safrinha: 100.000,00 kg → 51.684,38 kg."
        )),
        "{shown}"
    );
}

#[tokio::test]
async fn n2_the_preview_reads_each_name_once_however_many_lines_share_it() {
    let (server, state) = server(Shared::default()).await;
    let shown = ready(
        &server,
        json!([
            adjustment(Some(PARTNER_B), "decrease", PRODUCT),
            adjustment(Some(PARTNER_B), "decrease", PRODUCT),
            adjustment(Some(PARTNER_B), "decrease", PRODUCT),
        ]),
    )
    .await;

    for index in 0..3 {
        assert_eq!(
            lines(&shown, index)
                .iter()
                .filter(|line| line.starts_with("Saldo de X em Milho"))
                .count(),
            1,
            "{shown}"
        );
    }
    let mut reads = state.lock().unwrap().reads.clone();
    reads.sort();
    assert_eq!(
        reads,
        vec![
            format!("/harvests/{HARVEST}"),
            format!("/products/{PRODUCT}")
        ]
    );
}

fn exit(owner: &str) -> Value {
    json!({ "operation_id": "inventory_movement_register", "body": {
        "kind": "exit", "occurred_at": "2026-12-03T12:00:00Z",
        "lines": [{ "product_id": PRODUCT, "owner_id": owner, "harvest_id": HARVEST, "quantity": QUANTITY }],
    } })
}

const FEE_FREE: &str = "Retirada de sócio: sem taxa de secagem e limpeza.";

fn has_fee_free_line(shown: &Value, index: usize) -> bool {
    lines(shown, index).iter().any(|line| line == FEE_FREE)
}

#[tokio::test]
async fn adr0039_d7_a_shareholders_exit_is_told_fee_free_whatever_the_old_switch_says() {
    let (server, stock) = server(Shared::default()).await;
    let settings = |on: bool| {
        json!({
            "shareholder_withdrawals_fee_free": on,
            "shareholders": [{ "partner_id": PARTNER_B, "partner_name": null }],
        })
    };

    stock.lock().unwrap().settings = Some(settings(true));
    let on = ready(&server, json!([exit(PARTNER_B), exit(PARTNER_B)])).await;
    let reads_once = stock.lock().unwrap().settings_reads;
    let not_a_shareholder = ready(&server, json!([exit(PARTNER_A)])).await;
    stock.lock().unwrap().settings = Some(settings(false));
    let off = ready(&server, json!([exit(PARTNER_B)])).await;
    stock.lock().unwrap().settings = None;
    let unread = ready(&server, json!([exit(PARTNER_B)])).await;
    let reads_before_entry = stock.lock().unwrap().settings_reads;
    ready(
        &server,
        json!([adjustment(Some(PARTNER_B), "increase", PRODUCT)]),
    )
    .await;

    assert!(has_fee_free_line(&on, 0), "{on}");
    assert!(has_fee_free_line(&on, 1), "{on}");
    assert!(
        on["apply"]["items"][0]["summary"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line.as_str().is_some_and(|line| line.ends_with(FEE_FREE))),
        "{on}"
    );
    assert_eq!(reads_once, 1);
    assert!(
        !has_fee_free_line(&not_a_shareholder, 0),
        "{not_a_shareholder}"
    );
    assert!(has_fee_free_line(&off, 0), "{off}");
    assert!(!has_fee_free_line(&unread, 0), "{unread}");
    assert_eq!(stock.lock().unwrap().settings_reads, reads_before_entry);
}
