//! FIN-02: the preview of a purchase or a sale without a contract shows when its bill is due, by the
//! company's term, and sends that date. The API is faked.

use std::collections::HashMap;

use axum::extract::{Path, Query};
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000270";
const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000271";
const PURCHASE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000272";
const WAITING: &str = "0190a8a8-7b1c-7c3e-8f00-000000000273";
const WITHOUT_BUYER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000274";
const NO_TERM_DAY: &str = "2026-03-02";

/// Buyers have 2 business days and producers 5, but on a day whose answer has no term.
async fn default_due(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    let data = if query["on"] == NO_TERM_DAY {
        json!({ "sale": null, "purchase": null })
    } else {
        assert_eq!(query["on"], "2026-03-10");
        json!({
            "sale": { "business_days": 2, "due_on": "2026-03-12" },
            "purchase": { "business_days": 5, "due_on": "2026-03-17" },
        })
    };
    Json(json!({ "data": data }))
}

async fn previewed(items: Value) -> Value {
    let server = server_with(|resource| {
        write_api(resource, Shared::default())
            .route("/finance/default-due", get(default_due))
            .route(
                "/stock-balances",
                get(|| async {
                    Json(json!({
                        "data": [{
                            "company_id": COMPANY, "product_id": PRODUCT, "owner_id": PARTNER,
                            "harvest_id": null, "quantity": 6_000_000,
                        }],
                        "meta": { "page": 1, "per_page": 20, "total": 1 },
                    }))
                }),
            )
            .route(
                "/purchases/{id}",
                get(|| async {
                    Json(json!({ "data": {
                        "id": PURCHASE, "producer_id": PARTNER, "product_id": PRODUCT,
                        "quantity": 600_000, "purchased_on": "2026-03-10", "producer_note": "with_note",
                    } }))
                }),
            )
            .route(
                "/sales/{id}",
                get(|Path(id): Path<String>| async move {
                    let (buyer, value) = if id == WAITING {
                        (json!(PARTNER), Value::Null)
                    } else {
                        (Value::Null, json!(65_000))
                    };
                    Json(json!({ "data": {
                        "id": id, "version": 3, "quantity": 600_000, "sold_on": "2026-03-10",
                        "buyer_id": buyer, "value": value, "allocations": [],
                    } }))
                }),
            )
    })
    .await;
    let (error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": items }),
        )
        .await;
    assert!(!error, "{text}");
    serde_json::from_str(&text).unwrap()
}

/// The due date each item shows and the one it is sent with.
async fn due(item: Value) -> (Option<String>, Value) {
    let shown = previewed(json!([item])).await;
    let line = shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find_map(|line| line.strip_prefix("Vencimento: "))
        .map(str::to_owned);
    let sent = shown["apply"]["items"][0]["body"]["due_on"].clone();
    (line, sent)
}

fn purchase(extra: Value) -> Value {
    let mut body = json!({
        "producer_id": PARTNER, "product_id": PRODUCT, "quantity": 600_000,
        "purchased_on": "2026-03-10", "producer_note": "with_note",
    });
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }
    json!({ "operation_id": "finance_purchase_register", "body": body })
}

fn update(operation: &str, id: &str, body: Value) -> Value {
    json!({ "operation_id": operation, "path_params": { "id": id }, "body": body })
}

fn shown_and_sent(day: &str, sent: &str) -> (Option<String>, Value) {
    (Some(day.to_owned()), json!(sent))
}

#[tokio::test]
async fn a_purchase_without_a_contract_shows_and_sends_the_date_of_the_producers_term() {
    let spot = || json!({ "board_price_id": null });

    assert_eq!(
        due(purchase(json!({ "spot_price": spot() }))).await,
        shown_and_sent("17/03/2026", "2026-03-17")
    );
    assert_eq!(
        due(update(
            "finance_purchase_update",
            PURCHASE,
            json!({ "spot_price": spot() })
        ))
        .await,
        shown_and_sent("17/03/2026", "2026-03-17")
    );
    assert_eq!(
        due(purchase(
            json!({ "spot_price": spot(), "purchased_on": NO_TERM_DAY })
        ))
        .await,
        shown_and_sent("02/03/2026", NO_TERM_DAY)
    );
    assert_eq!(
        due(purchase(
            json!({ "spot_price": spot(), "due_on": "2026-04-30" })
        ))
        .await,
        shown_and_sent("30/04/2026", "2026-04-30")
    );
}

#[tokio::test]
async fn a_purchase_whose_bill_takes_no_date_shows_and_sends_none() {
    for extra in [
        json!({}),
        json!({ "contract": { "contract_id": PURCHASE } }),
        json!({
            "spot_price": { "board_price_id": null },
            "installments": [{ "due_on": "2026-04-10", "amount": 65_000 }],
        }),
    ] {
        assert_eq!(due(purchase(extra)).await, (None, Value::Null));
    }
}

#[tokio::test]
async fn a_sale_with_a_typed_price_and_a_buyer_shows_and_sends_the_date_of_the_buyers_term() {
    let sale = |id: &str, body: Value| update("finance_sale_update", id, body);

    assert_eq!(
        due(sale(WAITING, json!({ "price_per_sack": 6_500 }))).await,
        shown_and_sent("12/03/2026", "2026-03-12")
    );
    assert_eq!(
        due(sale(WITHOUT_BUYER, json!({ "price_per_sack": 6_500 }))).await,
        (None, Value::Null)
    );
    assert_eq!(
        due(sale(WAITING, json!({ "contract_id": PURCHASE }))).await,
        (None, Value::Null)
    );
}

/// The API takes a date only with a typed price.
#[tokio::test]
async fn a_priced_sale_that_gains_its_buyer_shows_the_date_and_sends_none() {
    let shown = due(update(
        "finance_sale_update",
        WITHOUT_BUYER,
        json!({ "buyer_id": PARTNER }),
    ))
    .await;

    assert_eq!(shown, (Some("12/03/2026".to_owned()), Value::Null));
}
