//! #145 S1-MCP (ADR 0052 D6, spec AC-12): an assistant stock batch may take
//! the company's own grain below zero only through the previewed batch token
//! the member confirmed; the model's flag is always dropped. The fake API
//! decides by product id what each route answers.

use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};
use crate::writes::batch_sha256;

const GRAIN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f1";
const NON_GRAIN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f2";
const HIDDEN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f3";
const UNNAMED_GRAIN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f4";
const UNQUANTIFIED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f8";
const HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f5";
const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f6";
const STORED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000f7";
const COMPANY_CURRENT: i64 = 50_000_000;
const QUANTITY: i64 = 75_926_040;
const WITHIN: i64 = 10_000_000;
const CHANGED: &str = "O lote mudou depois da prévia. Gere uma nova prévia.";

#[derive(Default)]
struct Stock {
    previews: Vec<Value>,
    batches: Vec<(String, Value)>,
}

type State = Arc<Mutex<Stock>>;

fn error(status: StatusCode, error: Value) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

fn decreases(movement: &Value) -> bool {
    match movement["kind"].as_str() {
        Some("adjustment") => movement["direction"] == "decrease",
        Some("exit" | "loss" | "transfer") => true,
        _ => false,
    }
}

fn previewed(body: &Value) -> Response {
    let movements = body["movements"].as_array().cloned().unwrap_or_default();
    if movements
        .iter()
        .any(|movement| movement["lines"][0]["product_id"] == HIDDEN)
    {
        return Json(json!({ "data": { "balance_checked": false, "balances": [], "negative_balances": [] } }))
            .into_response();
    }
    let mut balances = Vec::new();
    let mut negatives = Vec::new();
    for (index, movement) in movements.iter().enumerate() {
        let line = &movement["lines"][0];
        if !decreases(movement) || !line["owner_id"].is_null() {
            continue;
        }
        if line["product_id"] == NON_GRAIN {
            return error(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({
                    "code": "insufficient_stock", "message": "Saldo insuficiente no estoque da companhia.",
                    "field": "lines.0.quantity", "index": index,
                }),
            );
        }
        let resulting = COMPANY_CURRENT - line["quantity"].as_i64().unwrap_or_default();
        let balance = json!({
            "index": index, "line": 0, "product_id": line["product_id"], "owner_id": null,
            "harvest_id": line["harvest_id"], "unit": "kilogram",
            "current": COMPANY_CURRENT, "resulting": resulting,
        });
        if resulting < 0 {
            let mut negative = balance;
            negative["confirmation_required"] = json!(movement["confirm_negative_balance"] != true);
            negatives.push(negative);
        } else {
            let mut taken = balance;
            taken["below_zero"] = json!(false);
            if line["product_id"] == UNQUANTIFIED
                && let Some(fields) = taken.as_object_mut()
            {
                fields.remove("current");
                fields.remove("resulting");
            }
            balances.push(taken);
        }
    }
    Json(json!({ "data": {
        "balance_checked": true, "balances": balances, "negative_balances": negatives,
    } }))
    .into_response()
}

fn written(ledger: &Shared, header: &str, body: &Value) -> Response {
    let token = ledger
        .lock()
        .unwrap()
        .previews
        .last()
        .map(|items| batch_sha256(items.as_array().unwrap()));
    let sent = header
        .split("; ")
        .find_map(|part| part.strip_prefix("batch="))
        .map(str::to_owned);
    if token.is_none() || sent != token {
        return error(
            StatusCode::CONFLICT,
            json!({ "code": "confirmation_changed", "message": CHANGED }),
        );
    }
    let movements = body["movements"].as_array().cloned().unwrap_or_default();
    (
        StatusCode::CREATED,
        Json(json!({
            "data": movements.iter().map(|movement| json!({ "id": STORED, "kind": movement["kind"] })).collect::<Vec<_>>(),
            "negative_balances": [],
        })),
    )
        .into_response()
}

async fn server(ledger: Shared) -> (super::Server, State) {
    let state = State::default();
    let previews = state.clone();
    let batches = state.clone();
    let tokens = ledger.clone();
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
                    let tokens = tokens.clone();
                    async move {
                        let header = headers
                            .get("assistant-confirmation")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_owned();
                        let answer = written(&tokens, &header, &body);
                        if answer.status().is_success() {
                            state.lock().unwrap().batches.push((header, body));
                        }
                        answer
                    }
                }),
            )
            .route(
                "/products/{id}",
                get(|Path(id): Path<String>| async move {
                    if id == UNNAMED_GRAIN {
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                    Json(json!({ "data": { "id": id, "name": "Milho", "unit": "kilogram" } }))
                        .into_response()
                }),
            )
            .route(
                "/harvests/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": "Milho safrinha 2026" } }))
                }),
            )
    })
    .await;
    (server, state)
}

fn company_exit(product: &str, harvest: Option<&str>, quantity: i64) -> Value {
    json!({ "operation_id": "inventory_movement_register", "body": {
        "kind": "exit", "occurred_at": "2026-12-17T12:00:00Z",
        "lines": [{ "product_id": product, "owner_id": null, "harvest_id": harvest, "quantity": quantity }],
    } })
}

fn company_correction(product: &str) -> Value {
    json!({ "operation_id": "inventory_movement_register", "body": {
        "kind": "transfer", "transfer_purpose": "correction",
        "occurred_at": "2026-12-17T12:00:00Z",
        "lines": [
            { "product_id": product, "owner_id": null, "harvest_id": HARVEST, "quantity": QUANTITY },
            { "product_id": product, "owner_id": PARTNER, "harvest_id": HARVEST, "quantity": QUANTITY },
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
    assert_eq!(items[0]["path"], "/movements/batch", "{shown}");
    items[0]["body"].clone()
}

#[tokio::test]
async fn ac12_a_company_grain_correction_below_zero_shows_the_harvest_line_and_carries_the_flag() {
    let (server, stock) = server(Shared::default()).await;

    let shown = ready(&server, json!([company_correction(GRAIN)])).await;

    assert!(
        lines(&shown, 0).contains(&"Saldo negativo: este lançamento deixa o estoque da companhia em Milho, safra Milho safrinha 2026, em -25.926,04 kg (hoje: 50.000,00 kg). Ao confirmar, ele é lançado mesmo assim.".to_owned()),
        "{shown}"
    );
    assert_eq!(
        the_batch(&shown)["movements"][0]["confirm_negative_balance"],
        true,
        "{shown}"
    );
    assert!(stock.lock().unwrap().batches.is_empty());
}

#[tokio::test]
async fn ac12_a_company_grain_exit_without_harvest_says_sem_safra() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(&server, json!([company_exit(GRAIN, None, QUANTITY)])).await;

    assert!(
        lines(&shown, 0).contains(&"Saldo negativo: este lançamento deixa o estoque da companhia em Milho, sem safra, em -25.926,04 kg (hoje: 50.000,00 kg). Ao confirmar, ele é lançado mesmo assim.".to_owned()),
        "{shown}"
    );
}

#[tokio::test]
async fn ac12_the_models_flag_on_a_company_line_never_reaches_the_preview_route() {
    let (server, stock) = server(Shared::default()).await;

    ready(
        &server,
        json!([with_flag(company_exit(GRAIN, Some(HARVEST), QUANTITY))]),
    )
    .await;

    let sent = stock.lock().unwrap().previews[0].clone();
    assert!(
        sent["movements"][0]
            .get("confirm_negative_balance")
            .is_none(),
        "{sent}"
    );
}

#[tokio::test]
async fn ac12_the_models_flag_on_a_company_line_that_stays_covered_is_dropped() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([with_flag(company_exit(GRAIN, Some(HARVEST), WITHIN))]),
    )
    .await;

    assert!(
        the_batch(&shown)["movements"][0]
            .get("confirm_negative_balance")
            .is_none(),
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
async fn ac12_the_confirmed_company_flag_is_bound_to_the_batch_token() {
    let ledger = Shared::default();
    let (server, stock) = server(ledger.clone()).await;
    let shown = ready(&server, json!([company_correction(GRAIN)])).await;
    let token = batch_sha256(ledger.lock().unwrap().previews[0].as_array().unwrap());

    let (is_error, text) = server
        .call_as(FULL, "apply_confirmed", shown["apply"].clone())
        .await;

    assert!(!is_error, "{text}");
    let applied: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(applied["items"][0]["status"], "done", "{applied}");
    let stock = stock.lock().unwrap();
    let (header, body) = &stock.batches[0];
    assert!(header.ends_with(&format!("batch={token}")), "{header}");
    assert_eq!(
        body["movements"][0]["confirm_negative_balance"], true,
        "{body}"
    );
}

#[tokio::test]
async fn ac12_a_company_flag_added_after_the_preview_writes_nothing() {
    let (server, stock) = server(Shared::default()).await;
    let shown = ready(&server, json!([company_exit(GRAIN, Some(HARVEST), WITHIN)])).await;
    let mut forged = shown["apply"].clone();
    forged["items"][0]["body"]["movements"][0]["confirm_negative_balance"] = json!(true);

    let (is_error, text) = server.call_as(FULL, "apply_confirmed", forged).await;

    assert!(is_error, "{text}");
    assert_eq!(text, CHANGED);
    assert!(stock.lock().unwrap().batches.is_empty());
}

#[tokio::test]
async fn ac12_a_company_flag_removed_after_the_preview_writes_nothing() {
    let (server, stock) = server(Shared::default()).await;
    let shown = ready(&server, json!([company_correction(GRAIN)])).await;
    let mut forged = shown["apply"].clone();
    if let Some(body) = forged["items"][0]["body"]["movements"][0].as_object_mut() {
        body.remove("confirm_negative_balance");
    }

    let (is_error, text) = server.call_as(FULL, "apply_confirmed", forged).await;

    assert!(is_error, "{text}");
    assert_eq!(text, CHANGED);
    assert!(stock.lock().unwrap().batches.is_empty());
}

#[tokio::test]
async fn ac12_company_stock_outside_grain_keeps_the_refusal_and_gets_no_token() {
    let (server, _) = server(Shared::default()).await;

    let (is_error, shown, text) = preview(
        &server,
        json!([with_flag(company_exit(NON_GRAIN, Some(HARVEST), QUANTITY))]),
    )
    .await;

    assert!(!is_error, "{text}");
    assert!(shown["apply"].is_null(), "{shown}");
    assert_eq!(shown["items"][0]["ready"], false, "{shown}");
    assert_eq!(
        shown["items"][0]["check"]["code"], "insufficient_stock",
        "{shown}"
    );
    assert_eq!(
        shown["items"][0]["check"]["message"], "Saldo insuficiente no estoque da companhia.",
        "{shown}"
    );
}

#[tokio::test]
async fn ac24a_a_member_who_cannot_read_balances_gets_the_company_line_without_numbers_or_flag() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([with_flag(company_exit(HIDDEN, Some(HARVEST), QUANTITY))]),
    )
    .await;

    assert_eq!(
        lines(&shown, 0)
            .iter()
            .filter(|line| line.contains("saldo"))
            .collect::<Vec<_>>(),
        [
            "Não foi possível conferir o saldo do estoque da companhia com a sua permissão. Se o lançamento deixar o saldo negativo, ele não será lançado."
        ],
        "{shown}"
    );
    assert!(
        !lines(&shown, 0).iter().any(|line| line.contains(" kg")),
        "{shown}"
    );
    assert!(
        the_batch(&shown)["movements"][0]
            .get("confirm_negative_balance")
            .is_none(),
        "{shown}"
    );
}

#[tokio::test]
async fn ac24_a_company_negative_whose_names_cannot_be_read_gets_no_flag() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([company_exit(UNNAMED_GRAIN, Some(HARVEST), QUANTITY)]),
    )
    .await;

    assert!(
        lines(&shown, 0).contains(&"Não foi possível conferir o saldo do estoque da companhia agora. Se o lançamento deixar o saldo negativo, ele não será lançado.".to_owned()),
        "{shown}"
    );
    assert!(
        the_batch(&shown)["movements"][0]
            .get("confirm_negative_balance")
            .is_none(),
        "{shown}"
    );
}

#[tokio::test]
async fn ac12_the_preview_tool_no_longer_says_the_company_stock_never_goes_negative() {
    let (server, _) = server(Shared::default()).await;

    let body: Value = server
        .rpc(Some(FULL), "tools/list", json!({}))
        .await
        .json()
        .await
        .unwrap();

    let description = body["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "preview_write")
        .and_then(|tool| tool["description"].as_str())
        .unwrap()
        .to_owned();
    assert!(
        !description.contains("O estoque da companhia nunca fica negativo."),
        "{description}"
    );
    assert!(
        description.contains("No estoque da companhia, só saída, ajuste para menos e correção de dono ou safra de grão podem deixá-lo negativo, e só depois da confirmação do usuário. Outros produtos e outros lançamentos recusam com «Saldo insuficiente no estoque da companhia.»"),
        "{description}"
    );
}

#[tokio::test]
async fn a_covered_company_balance_without_its_quantities_gets_the_company_unread_line() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([company_exit(UNQUANTIFIED, Some(HARVEST), WITHIN)]),
    )
    .await;

    let shown_lines = lines(&shown, 0);
    assert!(
        shown_lines.contains(&"Não foi possível conferir o saldo do estoque da companhia agora. Se o lançamento deixar o saldo negativo, ele não será lançado.".to_owned()),
        "{shown}"
    );
    assert!(
        !shown_lines.iter().any(|line| line.contains("do parceiro")),
        "{shown}"
    );
}

fn partner_exit(quantity: i64) -> Value {
    json!({ "operation_id": "inventory_movement_register", "body": {
        "kind": "exit", "occurred_at": "2026-12-17T12:00:00Z",
        "lines": [{ "product_id": GRAIN, "owner_id": PARTNER, "harvest_id": HARVEST, "quantity": quantity }],
    } })
}

#[tokio::test]
async fn ac12_a_line_switched_from_partner_to_company_after_the_preview_writes_nothing() {
    let (server, stock) = server(Shared::default()).await;
    let shown = ready(&server, json!([partner_exit(WITHIN)])).await;
    let mut forged = shown["apply"].clone();
    let movement = &mut forged["items"][0]["body"]["movements"][0];
    movement["lines"][0]["owner_id"] = Value::Null;
    movement["lines"][0]["quantity"] = json!(QUANTITY);
    movement["confirm_negative_balance"] = json!(true);

    let (is_error, text) = server.call_as(FULL, "apply_confirmed", forged).await;

    assert!(is_error, "{text}");
    assert_eq!(text, CHANGED);
    assert!(stock.lock().unwrap().batches.is_empty());
}

#[tokio::test]
async fn ac12_a_confirmed_token_replayed_on_a_larger_company_quantity_writes_nothing() {
    let (server, stock) = server(Shared::default()).await;
    let shown = ready(&server, json!([company_correction(GRAIN)])).await;
    let mut forged = shown["apply"].clone();
    forged["items"][0]["body"]["movements"][0]["lines"][0]["quantity"] = json!(QUANTITY * 2);

    let (is_error, text) = server.call_as(FULL, "apply_confirmed", forged).await;

    assert!(is_error, "{text}");
    assert_eq!(text, CHANGED);
    assert!(stock.lock().unwrap().batches.is_empty());
}

#[tokio::test]
async fn ac12_in_a_mixed_batch_only_the_negative_company_item_carries_the_flag() {
    let (server, _) = server(Shared::default()).await;

    let shown = ready(
        &server,
        json!([
            with_flag(partner_exit(WITHIN)),
            company_exit(GRAIN, Some(HARVEST), QUANTITY),
            with_flag(company_exit(GRAIN, Some(HARVEST), WITHIN)),
        ]),
    )
    .await;

    let batch = the_batch(&shown);
    assert!(
        batch["movements"][0]
            .get("confirm_negative_balance")
            .is_none(),
        "{shown}"
    );
    assert_eq!(batch["movements"][1]["confirm_negative_balance"], true);
    assert!(
        batch["movements"][2]
            .get("confirm_negative_balance")
            .is_none(),
        "{shown}"
    );
}

#[tokio::test]
async fn ac12_the_single_movement_route_is_refused_on_apply_even_with_the_company_flag() {
    let (server, stock) = server(Shared::default()).await;
    let shown = ready(&server, json!([company_correction(GRAIN)])).await;
    let mut forged = shown["apply"].clone();
    let movement = forged["items"][0]["body"]["movements"][0].clone();
    forged["items"][0]["path"] = json!("/movements");
    forged["items"][0]["body"] = movement;

    let (is_error, text) = server.call_as(FULL, "apply_confirmed", forged).await;

    assert!(is_error, "{text}");
    assert!(stock.lock().unwrap().batches.is_empty());
}
