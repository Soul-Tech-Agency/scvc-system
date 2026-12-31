//! QA (H4b, AC-3b): the cases the developer's suite leaves open, on a fake
//! of `GET /stock-balances` that keeps a balance per (company, harvest), a
//! 403 product, a nameless row, and a `POST /purchases` that refuses a
//! negative result without `confirm_negative_balance`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query};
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
const NAMELESS_PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c5";
const OTHER_PRODUCER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c6";
const HINT: &str = "A compra deixaria o saldo do produtor negativo, e a prévia não mostrou isso. Gere uma nova prévia; se o saldo não puder ser conferido, lance a compra pela tela.";
const MESSAGE: &str =
    "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";

const fn sc(sacks: i64) -> i64 {
    sacks * 60_000
}

#[derive(Default)]
struct Ledger {
    /// (product, producer, harvest) -> grams; a missing key has no row.
    balances: HashMap<(String, String, Option<String>), i64>,
    posted: Vec<Value>,
    reads: usize,
    /// GETs of `/products/{id}` and `/harvests/{id}` (the name lookups).
    name_reads: usize,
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
    let products = state.clone();
    let harvests = state.clone();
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
                        let nameless = product == NAMELESS_PRODUCT;
                        Json(json!({ "data": [{
                            "company_id": COMPANY, "product_id": product,
                            "product_name": if nameless { Value::Null } else { json!("Soja") },
                            "owner_id": producer,
                            "owner_name": if nameless { Value::Null } else { json!("João Silva") },
                            "harvest_id": harvest, "harvest_name": harvest.as_ref().map(|_| "2025/26"),
                            "quantity": grams, "negative": grams < 0,
                        }], "meta": { "page": 1, "per_page": 20, "total": 1 } }))
                        .into_response()
                    }
                }),
            )
            .route(
                "/products/{id}",
                get(move |Path(id): Path<String>| {
                    let state = products.clone();
                    async move {
                        state.lock().unwrap().name_reads += 1;
                        Json(json!({ "data": { "id": id, "name": "Milho" } }))
                    }
                }),
            )
            .route(
                "/harvests/{id}",
                get(move |Path(id): Path<String>| {
                    let state = harvests.clone();
                    async move {
                        state.lock().unwrap().name_reads += 1;
                        Json(json!({ "data": { "id": id, "name": "2024/25" } }))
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
                        if after < 0 && body["confirm_negative_balance"] != true {
                            return (
                                StatusCode::UNPROCESSABLE_ENTITY,
                                Json(json!({ "error": { "code": "negative_balance_unconfirmed", "message": MESSAGE } })),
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

/// The flag of the item's apply body: `None` when absent; a non-boolean panics.
fn flag(shown: &Value, index: usize) -> Option<bool> {
    match shown["apply"]["items"][index]["body"].get("confirm_negative_balance") {
        None => None,
        Some(Value::Bool(flag)) => Some(*flag),
        other => panic!("flag is not a boolean: {other:?}"),
    }
}

// AC-3b 5 with a real 403: the member cannot read stock. Fallback line naming the
// partner, no flag, preview stays ready; a negative write then fails with the API's message
// and the new-preview hint, nothing recorded; a covered write still goes through unflagged.
#[tokio::test]
async fn a_forbidden_stock_read_falls_back_and_never_confirms() {
    let (server, state) = server(&[(DENIED_PRODUCT, PRODUCER, Some(HARVEST), sc(10))]).await;
    let shown = preview(
        &server,
        json!([
            purchase(
                DENIED_PRODUCT,
                PRODUCER,
                Some(HARVEST),
                sc(50),
                json!({ "confirm_negative_balance": true })
            ),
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
        assert_eq!(flag(&shown, index), None);
    }
    let answer = apply(&server, &shown).await;
    assert_eq!(answer["items"][0]["status"], "failed", "{answer}");
    assert_eq!(answer["items"][0]["code"], "negative_balance_unconfirmed");
    assert_eq!(answer["items"][0]["hint"], HINT);
    assert_eq!(answer["items"][0]["message"], MESSAGE);
    let ledger = state.lock().unwrap();
    // The negative write left the balance alone; the covered one (5 sc of 10) went through.
    assert_eq!(
        ledger.balances[&key(DENIED_PRODUCT, PRODUCER, Some(HARVEST))],
        sc(5)
    );
    assert!(
        ledger
            .posted
            .iter()
            .all(|body| body.get("confirm_negative_balance").is_none())
    );
}

// Rounding near zero: the shortfall is shown half up to two decimals, the line and the flag
// follow the grams (a shortfall that rounds to 0,00 sc is still a negative balance).
#[tokio::test]
async fn rounding_near_zero_follows_the_grams() {
    let (server, _) = server(&[
        (PRODUCT, PRODUCER, Some(HARVEST), 0),
        (PRODUCT, PRODUCER, Some(OTHER_HARVEST), sc(2) - 1),
    ])
    .await;
    let shown = preview(
        &server,
        json!([
            purchase(PRODUCT, PRODUCER, Some(HARVEST), 1, json!({})),
            purchase(PRODUCT, PRODUCER, Some(HARVEST), 299, json!({})),
        ]),
    )
    .await;
    // 1 g: 0,00 sc; the batch tally then makes the second item 300 g short: 0,01 sc.
    let first = balance_line(&shown, 0).unwrap();
    assert!(
        first.contains("negativo em 0,00 sc (hoje: 0,00 sc)"),
        "{first}"
    );
    assert_eq!(flag(&shown, 0), Some(true));
    let second = balance_line(&shown, 1).unwrap();
    assert!(
        second.contains("negativo em 0,01 sc (hoje: -0,00 sc)"),
        "{second}"
    );
    assert_eq!(flag(&shown, 1), Some(true));

    // Exactly the balance: no line. One gram more: the line.
    let shown = preview(
        &server,
        json!([purchase(
            PRODUCT,
            PRODUCER,
            Some(OTHER_HARVEST),
            sc(2) - 1,
            json!({})
        )]),
    )
    .await;
    assert_eq!(balance_line(&shown, 0), None);
    assert_eq!(flag(&shown, 0), None);
    let shown = preview(
        &server,
        json!([purchase(
            PRODUCT,
            PRODUCER,
            Some(OTHER_HARVEST),
            sc(2),
            json!({})
        )]),
    )
    .await;
    assert!(
        balance_line(&shown, 0)
            .unwrap()
            .contains("negativo em 0,00 sc (hoje: 2,00 sc)")
    );
    assert_eq!(flag(&shown, 0), Some(true));
}

// Batch: the tally is per (product, producer, harvest); a purchase with and a purchase
// without harvest, another harvest and another producer never share a balance; a balance
// already negative keeps going down item by item.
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
    let shown = preview(
        &server,
        json!([
            purchase(PRODUCT, PRODUCER, Some(HARVEST), sc(60), json!({})),
            purchase(PRODUCT, PRODUCER, None, sc(60), json!({})),
            purchase(PRODUCT, PRODUCER, Some(OTHER_HARVEST), sc(60), json!({})),
            purchase(PRODUCT, OTHER_PRODUCER, Some(HARVEST), sc(60), json!({})),
            purchase(PRODUCT, PRODUCER, Some(HARVEST), sc(60), json!({})),
            purchase(PRODUCT, OTHER_PRODUCER, None, sc(10), json!({})),
            purchase(PRODUCT, OTHER_PRODUCER, None, sc(10), json!({})),
        ]),
    )
    .await;
    let flags: Vec<Option<bool>> = (0..7).map(|index| flag(&shown, index)).collect();
    assert_eq!(
        flags,
        [None, None, None, None, Some(true), Some(true), Some(true)],
        "{shown}"
    );
    assert!(
        balance_line(&shown, 4)
            .unwrap()
            .contains("negativo em 20,00 sc (hoje: 40,00 sc)")
    );
    assert!(
        balance_line(&shown, 5)
            .unwrap()
            .contains("sem safra, negativo em 15,00 sc (hoje: -5,00 sc)")
    );
    assert!(
        balance_line(&shown, 6)
            .unwrap()
            .contains("sem safra, negativo em 25,00 sc (hoje: -15,00 sc)")
    );

    let answer = apply(&server, &shown).await;
    assert!(
        (0..7).all(|index| answer["items"][index]["status"] == "done"),
        "{answer}"
    );
    let ledger = state.lock().unwrap();
    assert_eq!(
        ledger.balances[&key(PRODUCT, PRODUCER, Some(HARVEST))],
        -sc(20)
    );
    assert_eq!(
        ledger.balances[&key(PRODUCT, OTHER_PRODUCER, None)],
        -sc(25)
    );
}

// A flag sent by the model is never kept as sent: dropped when the line is not shown,
// replaced by the enricher's `true` when it is; also on a body the enricher cannot read.
#[tokio::test]
async fn a_model_sent_flag_never_survives() {
    let (server, _) = server(&[(PRODUCT, PRODUCER, Some(HARVEST), sc(100))]).await;
    for sent in [json!(true), json!(false)] {
        let covered = purchase(
            PRODUCT,
            PRODUCER,
            Some(HARVEST),
            sc(10),
            json!({ "confirm_negative_balance": sent }),
        );
        let negative = purchase(
            PRODUCT,
            PRODUCER,
            Some(HARVEST),
            sc(200),
            json!({ "confirm_negative_balance": sent }),
        );
        let zero = purchase(
            PRODUCT,
            PRODUCER,
            Some(HARVEST),
            0,
            json!({ "confirm_negative_balance": sent }),
        );
        let shown = preview(&server, json!([covered, negative, zero])).await;
        assert_eq!(flag(&shown, 0), None, "{sent} {shown}");
        assert_eq!(flag(&shown, 1), Some(true), "{sent} {shown}");
        assert!(balance_line(&shown, 1).is_some());
        assert_eq!(flag(&shown, 2), None, "{sent} {shown}");
        assert_eq!(balance_line(&shown, 2), None);
    }
}

// The flag is part of what the batch hash covers: the hash the preview announced is the one
// of the apply items with the flag, and the same items without it, or with it added to an
// item that had none, hash differently.
#[tokio::test]
async fn the_flag_is_bound_by_the_batch_hash() {
    let (server, _) = server(&[(PRODUCT, PRODUCER, Some(HARVEST), sc(100))]).await;
    let shown = preview(
        &server,
        json!([
            purchase(PRODUCT, PRODUCER, Some(HARVEST), sc(10), json!({})),
            purchase(PRODUCT, PRODUCER, Some(HARVEST), sc(200), json!({})),
        ]),
    )
    .await;
    let items = shown["apply"]["items"].as_array().unwrap().clone();
    let announced = crate::writes::batch_sha256(&items);
    let mut added = items.clone();
    added[0]["body"]["confirm_negative_balance"] = json!(true);
    let mut removed = items.clone();
    removed[1]["body"]
        .as_object_mut()
        .unwrap()
        .remove("confirm_negative_balance");
    assert_ne!(announced, crate::writes::batch_sha256(&added));
    assert_ne!(announced, crate::writes::batch_sha256(&removed));
    assert_eq!(flag(&shown, 0), None);
    assert_eq!(flag(&shown, 1), Some(true));
}

// AC-3b 4 with a batch: the balances fell after the preview; nothing is written for the
// items that would go negative, the API's message and the hint come back, no flag is added
// to any body, and a balance that rose does not make the write fail.
#[tokio::test]
async fn an_apply_after_a_changed_balance_writes_nothing_negative() {
    let (server, state) = server(&[
        (PRODUCT, PRODUCER, Some(HARVEST), sc(100)),
        (PRODUCT, PRODUCER, None, sc(100)),
    ])
    .await;
    let shown = preview(
        &server,
        json!([
            purchase(PRODUCT, PRODUCER, Some(HARVEST), sc(80), json!({})),
            purchase(PRODUCT, PRODUCER, None, sc(150), json!({})),
        ]),
    )
    .await;
    assert_eq!(balance_line(&shown, 0), None);
    assert_eq!(flag(&shown, 1), Some(true));
    {
        let mut ledger = state.lock().unwrap();
        ledger
            .balances
            .insert(key(PRODUCT, PRODUCER, Some(HARVEST)), sc(10));
        ledger
            .balances
            .insert(key(PRODUCT, PRODUCER, None), sc(1_000));
    }
    let answer = apply(&server, &shown).await;
    assert_eq!(answer["items"][0]["status"], "failed", "{answer}");
    assert_eq!(answer["items"][0]["code"], "negative_balance_unconfirmed");
    assert_eq!(answer["items"][0]["hint"], HINT);
    // `negative_balance_unconfirmed` does not stop the batch; the second item was flagged in
    // the preview, its balance rose, so it is written with the flag the preview showed.
    assert_eq!(answer["items"][1]["status"], "done", "{answer}");
    let ledger = state.lock().unwrap();
    assert_eq!(
        ledger.balances[&key(PRODUCT, PRODUCER, Some(HARVEST))],
        sc(10)
    );
    assert_eq!(ledger.balances[&key(PRODUCT, PRODUCER, None)], sc(850));
    assert!(ledger.posted[0].get("confirm_negative_balance").is_none());
    assert_eq!(ledger.posted.len(), 2);
    assert_eq!(ledger.posted[1]["confirm_negative_balance"], true);
}

// F1 (H4b, fixed in 4e58a16e): null row names never print "?".
// The row names come from the API; a row without names (null) must not put "?" in the line.
#[tokio::test]
async fn a_row_without_names_does_not_print_placeholders() {
    let (server, _) = server(&[(NAMELESS_PRODUCT, PRODUCER, Some(HARVEST), sc(1))]).await;
    let shown = preview(
        &server,
        json!([purchase(
            NAMELESS_PRODUCT,
            PRODUCER,
            Some(HARVEST),
            sc(5),
            json!({})
        )]),
    )
    .await;
    let line = balance_line(&shown, 0).unwrap();
    assert!(!line.contains('?'), "{line}");
}

// A non-boolean flag is refused by the body schema before any read: fail closed.
#[tokio::test]
async fn a_non_boolean_model_flag_is_refused_at_preview() {
    let (server, state) = server(&[(PRODUCT, PRODUCER, Some(HARVEST), sc(100))]).await;
    for sent in [json!("true"), json!(1), json!(null)] {
        let items = json!([purchase(
            PRODUCT,
            PRODUCER,
            Some(HARVEST),
            sc(10),
            json!({ "confirm_negative_balance": sent })
        )]);
        let (is_error, _) = server
            .call_as(
                FULL,
                "preview_write",
                json!({ "company_id": COMPANY, "items": items }),
            )
            .await;
        assert!(is_error, "{sent}");
    }
    assert!(state.lock().unwrap().posted.is_empty());
}

// L-3 (bf9c80b6): names are read only for a line that shows them. A purchase the nameless
// row covers has no line, no flag and reads no product or harvest record; the same row
// with a purchase that goes negative does read them (F1 still holds).
#[tokio::test]
async fn a_covered_purchase_on_a_nameless_row_reads_no_name() {
    let (server, state) = server(&[(NAMELESS_PRODUCT, PRODUCER, Some(HARVEST), sc(10))]).await;
    let shown = preview(
        &server,
        json!([purchase(
            NAMELESS_PRODUCT,
            PRODUCER,
            Some(HARVEST),
            sc(4),
            json!({ "confirm_negative_balance": true })
        )]),
    )
    .await;
    assert_eq!(balance_line(&shown, 0), None, "{shown}");
    assert_eq!(flag(&shown, 0), None);
    assert_ne!(shown["items"][0]["ready"], false, "{shown}");
    assert_eq!(state.lock().unwrap().name_reads, 0);

    let shown = preview(
        &server,
        json!([purchase(
            NAMELESS_PRODUCT,
            PRODUCER,
            Some(HARVEST),
            sc(40),
            json!({})
        )]),
    )
    .await;
    let line = balance_line(&shown, 0).unwrap();
    assert!(!line.contains('?'), "{line}");
    assert!(line.contains("negativo em 30,00 sc"), "{line}");
    assert_eq!(flag(&shown, 0), Some(true));
    assert!(state.lock().unwrap().name_reads >= 1);
}
