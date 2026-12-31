//! QA (H4b, now AC-10 of #157): the cases the developer's suite leaves open,
//! on a fake of `GET /stock-balances` that keeps a balance per (product,
//! producer, harvest), a 403 product, and a `POST /purchases` that refuses to
//! pass what the producer has.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const PRODUCER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c0";
const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c1";
const HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c2";
const OTHER_HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c3";
const DENIED_PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c4";
const OTHER_PRODUCER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c6";
const MESSAGE: &str =
    "O produtor tem 10,00 sc (600 kg) nesta safra. A compra não pode passar disso.";

const fn sc(sacks: i64) -> i64 {
    sacks * 60_000
}

#[derive(Default)]
struct Ledger {
    /// (product, producer, harvest) -> grams; a missing key has no row.
    balances: HashMap<(String, String, Option<String>), i64>,
    posted: Vec<Value>,
    reads: usize,
}

type State = Arc<Mutex<Ledger>>;

fn key(product: &str, producer: &str, harvest: Option<&str>) -> (String, String, Option<String>) {
    (
        product.to_owned(),
        producer.to_owned(),
        harvest.map(str::to_owned),
    )
}

async fn server(rows: &[(&str, &str, Option<&str>, i64)]) -> (super::Server, State) {
    let state = State::default();
    for (product, producer, harvest, grams) in rows {
        state
            .lock()
            .unwrap()
            .balances
            .insert(key(product, producer, *harvest), *grams);
    }
    let reads = state.clone();
    let writes = state.clone();
    let server = server_with(move |resource| {
        write_api(resource, Shared::default())
            .route(
                "/stock-balances",
                get(move |Query(query): Query<HashMap<String, String>>| {
                    let state = reads.clone();
                    async move {
                        let mut ledger = state.lock().unwrap();
                        ledger.reads += 1;
                        let product = query["product_id"].clone();
                        if product == DENIED_PRODUCT {
                            return (
                                StatusCode::FORBIDDEN,
                                Json(json!({ "error": { "code": "forbidden", "message": "Sem permissão." } })),
                            )
                                .into_response();
                        }
                        let producer = query["owner_id"].clone();
                        let harvest = query.get("harvest_id").cloned();
                        let Some(grams) = ledger.balances.get(&key(&product, &producer, harvest.as_deref())).copied() else {
                            return Json(json!({ "data": [], "meta": { "page": 1, "per_page": 20, "total": 0 } })).into_response();
                        };
                        Json(json!({ "data": [{
                            "company_id": COMPANY, "product_id": product, "product_name": "Soja",
                            "owner_id": producer, "owner_name": "João Silva",
                            "harvest_id": harvest, "harvest_name": harvest.as_ref().map(|_| "2025/26"),
                            "quantity": grams, "negative": grams < 0,
                        }], "meta": { "page": 1, "per_page": 20, "total": 1 } }))
                        .into_response()
                    }
                }),
            )
            .route("/purchases",
                post(move |Json(body): Json<Value>| {
                    let state = writes.clone();
                    async move {
                        let mut ledger = state.lock().unwrap();
                        ledger.posted.push(body.clone());
                        let k = key(
                            body["product_id"].as_str().unwrap(),
                            body["producer_id"].as_str().unwrap(),
                            body["harvest_id"].as_str(),
                        );
                        let after = ledger.balances.get(&k).copied().unwrap_or_default()
                            - body["quantity"].as_i64().unwrap_or_default();
                        if after < 0 {
                            return (
                                StatusCode::UNPROCESSABLE_ENTITY,
                                Json(json!({ "error": { "code": "purchase_above_balance", "message": MESSAGE, "field": "quantity" } })),
                            )
                                .into_response();
                        }
                        ledger.balances.insert(k, after);
                        (StatusCode::CREATED, Json(json!({ "data": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000d0" } }))).into_response()
                    }
                }),
            )
    })
    .await;
    (server, state)
}

fn purchase(
    product: &str,
    producer: &str,
    harvest: Option<&str>,
    grams: i64,
    extra: Value,
) -> Value {
    let mut body = json!({
        "producer_id": producer, "product_id": product,
        "quantity": grams, "purchased_on": "2026-11-16",
    });
    if let Some(harvest) = harvest {
        body["harvest_id"] = json!(harvest);
    }
    for (name, value) in extra.as_object().unwrap() {
        body[name] = value.clone();
    }
    json!({ "operation_id": "finance_purchase_register", "body": body })
}

async fn preview(server: &super::Server, items: Value) -> Value {
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": items }),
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

fn balance_line(shown: &Value, index: usize) -> Option<String> {
    shown["items"][index]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|line| line.contains("aldo"))
        .map(str::to_owned)
}

/// What the refused item says the producer has; `None` for an item that may go.
fn refused(shown: &Value, index: usize) -> Option<String> {
    let check = shown["items"][index].get("check")?;
    assert_eq!(check["code"], "purchase_above_balance", "{shown}");
    let message = check["message"].as_str().unwrap();
    let has = message
        .strip_prefix("O produtor tem ")
        .and_then(|rest| rest.strip_suffix(". A compra não pode passar disso."));
    Some(has.unwrap().to_owned())
}

// With a real 403 the member cannot read stock: the line names the partner, the preview stays
// ready, and the API answers; a covered write of the same batch still goes through.
#[tokio::test]
async fn a_forbidden_stock_read_leaves_the_answer_to_the_api() {
    let (server, state) = server(&[(DENIED_PRODUCT, PRODUCER, Some(HARVEST), sc(10))]).await;
    let shown = preview(
        &server,
        json!([
            purchase(DENIED_PRODUCT, PRODUCER, Some(HARVEST), sc(50), json!({})),
            purchase(DENIED_PRODUCT, PRODUCER, Some(HARVEST), sc(5), json!({})),
        ]),
    )
    .await;
    for index in 0..2 {
        assert!(
            balance_line(&shown, index)
                .unwrap()
                .starts_with("Não foi possível conferir o saldo"),
            "{shown}"
        );
        assert_ne!(shown["items"][index]["ready"], false, "{shown}");
    }
    let answer = apply(&server, &shown).await;
    assert_eq!(answer["items"][0]["status"], "failed", "{answer}");
    assert_eq!(answer["items"][0]["code"], "purchase_above_balance");
    assert_eq!(answer["items"][0]["message"], MESSAGE);
    // The refused write left the balance alone; the covered one (5 sc of 10) went through.
    assert_eq!(
        state.lock().unwrap().balances[&key(DENIED_PRODUCT, PRODUCER, Some(HARVEST))],
        sc(5)
    );
}

// The refusal follows the grams, not the rounded sacas: the balance to the gram is accepted.
#[tokio::test]
async fn rounding_near_the_balance_follows_the_grams() {
    let (server, _) = server(&[
        (PRODUCT, PRODUCER, Some(HARVEST), 0),
        (PRODUCT, PRODUCER, Some(OTHER_HARVEST), sc(2) - 1),
    ])
    .await;
    for (harvest, grams, has) in [
        (HARVEST, 1, Some("0,00 sc (0 kg) nesta safra")),
        (OTHER_HARVEST, sc(2) - 1, None),
        (
            OTHER_HARVEST,
            sc(2),
            Some("2,00 sc (119,999 kg) nesta safra"),
        ),
    ] {
        let item = purchase(PRODUCT, PRODUCER, Some(harvest), grams, json!({}));
        let shown = preview(&server, json!([item])).await;
        assert_eq!(refused(&shown, 0).as_deref(), has, "{shown}");
        assert_eq!(shown["apply"].is_null(), has.is_some(), "{shown}");
    }
}

// Batch: the tally is per (product, producer, harvest); a purchase with and a purchase
// without harvest, another harvest and another producer never share a balance.
#[tokio::test]
async fn the_batch_tally_is_per_balance_key() {
    let (server, state) = server(&[
        (PRODUCT, PRODUCER, Some(HARVEST), sc(100)),
        (PRODUCT, PRODUCER, None, sc(100)),
        (PRODUCT, PRODUCER, Some(OTHER_HARVEST), sc(100)),
        (PRODUCT, OTHER_PRODUCER, Some(HARVEST), sc(100)),
        (PRODUCT, OTHER_PRODUCER, None, -sc(5)),
    ])
    .await;
    let covered = [
        purchase(PRODUCT, PRODUCER, Some(HARVEST), sc(60), json!({})),
        purchase(PRODUCT, PRODUCER, None, sc(60), json!({})),
        purchase(PRODUCT, PRODUCER, Some(OTHER_HARVEST), sc(60), json!({})),
        purchase(PRODUCT, OTHER_PRODUCER, Some(HARVEST), sc(60), json!({})),
    ];
    let mut items = covered.to_vec();
    items.push(purchase(
        PRODUCT,
        PRODUCER,
        Some(HARVEST),
        sc(60),
        json!({}),
    ));
    items.push(purchase(PRODUCT, OTHER_PRODUCER, None, sc(10), json!({})));

    let shown = preview(&server, json!(items)).await;

    let answers: Vec<Option<String>> = (0..6).map(|index| refused(&shown, index)).collect();
    assert_eq!(
        answers,
        [
            None,
            None,
            None,
            None,
            Some("40,00 sc (2.400 kg) nesta safra".to_owned()),
            Some("0,00 sc (0 kg) sem safra".to_owned()),
        ],
        "{shown}"
    );
    assert_eq!(shown["apply"], Value::Null, "{shown}");

    let shown = preview(&server, json!(covered)).await;
    let answer = apply(&server, &shown).await;
    assert!(
        (0..4).all(|index| answer["items"][index]["status"] == "done"),
        "{answer}"
    );
    assert_eq!(
        state.lock().unwrap().balances[&key(PRODUCT, PRODUCER, Some(HARVEST))],
        sc(40)
    );
}

// What the API no longer reads, or the preview fills itself, is refused as an unknown field
// before any read.
#[tokio::test]
async fn a_confirmation_or_an_excess_sent_by_the_model_is_refused_at_preview() {
    let (server, state) = server(&[(PRODUCT, PRODUCER, Some(HARVEST), sc(100))]).await;
    for (field, sent) in [
        ("confirm_negative_balance", json!(true)),
        ("confirm_negative_balance", json!(false)),
        ("over_contract_quantity", json!(sc(1))),
    ] {
        let items = json!([purchase(
            PRODUCT,
            PRODUCER,
            Some(HARVEST),
            sc(10),
            json!({ field: sent })
        )]);
        let (is_error, text) = server
            .call_as(
                FULL,
                "preview_write",
                json!({ "company_id": COMPANY, "items": items }),
            )
            .await;
        assert!(is_error, "{field}: {text}");
        assert!(text.contains(field), "{field}: {text}");
    }
    let ledger = state.lock().unwrap();
    assert_eq!(ledger.reads, 0);
    assert!(ledger.posted.is_empty());
}

// The balances changed after the preview: the item that no longer fits writes nothing and
// brings the API's message, and the rest of the batch goes on.
#[tokio::test]
async fn an_apply_after_a_changed_balance_writes_only_what_still_fits() {
    let (server, state) = server(&[
        (PRODUCT, PRODUCER, Some(HARVEST), sc(100)),
        (PRODUCT, PRODUCER, None, sc(100)),
    ])
    .await;
    let shown = preview(
        &server,
        json!([
            purchase(PRODUCT, PRODUCER, Some(HARVEST), sc(80), json!({})),
            purchase(PRODUCT, PRODUCER, None, sc(50), json!({})),
        ]),
    )
    .await;
    state
        .lock()
        .unwrap()
        .balances
        .insert(key(PRODUCT, PRODUCER, Some(HARVEST)), sc(10));

    let answer = apply(&server, &shown).await;

    assert_eq!(answer["items"][0]["status"], "failed", "{answer}");
    assert_eq!(answer["items"][0]["code"], "purchase_above_balance");
    assert_eq!(answer["items"][1]["status"], "done", "{answer}");
    let ledger = state.lock().unwrap();
    assert_eq!(
        ledger.balances[&key(PRODUCT, PRODUCER, Some(HARVEST))],
        sc(10)
    );
    assert_eq!(ledger.balances[&key(PRODUCT, PRODUCER, None)], sc(50));
}
