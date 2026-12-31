//! FIN-02: the preview of a purchase or a sale without a contract shows when its bill is due, by the
//! company's term, and sends that date; the one of a split shows it for the part without a contract.
//! The API is faked.

use std::collections::HashMap;

use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::{MethodRouter, get};
use chrono::Utc;
use chrono_tz::America::Sao_Paulo;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000270";
const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000271";
const PURCHASE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000272";
const WAITING: &str = "0190a8a8-7b1c-7c3e-8f00-000000000273";
const WITHOUT_BUYER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000274";
const PRICED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000275";
const ON_ONE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000276";
const ON_TWO: &str = "0190a8a8-7b1c-7c3e-8f00-000000000277";
const CONTRACT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000278";
const OTHER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000279";
const NO_TERM_DAY: &str = "2026-03-02";

/// Buyers have 2 business days and producers 5, but on a day whose answer has no term. A price
/// agreed after the operation counts from today, answered as 20/03 for a sale and 27/03 for a
/// purchase.
async fn default_due(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    let (sale, purchase) = match query["on"].as_str() {
        NO_TERM_DAY => return no_term().await,
        "2026-03-10" => ("2026-03-12", "2026-03-17"),
        on => {
            let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
            assert_eq!(on, today.to_string());
            ("2026-03-20", "2026-03-27")
        }
    };
    Json(json!({ "data": {
        "sale": { "business_days": 2, "due_on": sale },
        "purchase": { "business_days": 5, "due_on": purchase },
    } }))
}

async fn no_term() -> Json<Value> {
    Json(json!({ "data": { "sale": null, "purchase": null } }))
}

/// A load of 10 sacas: `PRICED` has a bill of its own, `ON_ONE` is whole on `CONTRACT` and `ON_TWO`
/// has a part there and another on `OTHER`.
fn sale_view(id: &str) -> Value {
    let part = |contract: &str, due_on: &str| json!({ "contract_id": contract, "quantity": 300_000, "title_next_due_on": due_on });
    let mut sale = json!({
        "id": id, "version": 3, "quantity": 600_000, "sold_on": "2026-03-10",
        "buyer_id": PARTNER, "value": null, "contract_id": null, "title_next_due_on": null,
        "allocations": [],
    });
    match id {
        WITHOUT_BUYER => {
            sale["buyer_id"] = Value::Null;
            sale["value"] = json!(65_000);
        }
        PRICED => sale["title_next_due_on"] = json!("2026-03-31"),
        ON_ONE => {
            sale["contract_id"] = json!(CONTRACT);
            sale["title_next_due_on"] = json!("2026-03-10");
            sale["allocations"] = json!([part(CONTRACT, "2026-03-10")]);
        }
        ON_TWO => {
            sale["allocations"] = json!([part(CONTRACT, "2026-03-10"), part(OTHER, "2026-04-30")]);
        }
        _ => {}
    }
    sale
}

async fn previewed(default_due: MethodRouter, items: Value) -> Value {
    let server = server_with(|resource| {
        write_api(resource, Shared::default())
            .route("/finance/default-due", default_due)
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
                    Json(json!({ "data": sale_view(&id) }))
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

/// The due date an item shows and the one it is sent with.
async fn due_by(default_due: MethodRouter, label: &str, item: Value) -> (Option<String>, Value) {
    let shown = previewed(default_due, json!([item])).await;
    let line = shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find_map(|line| line.strip_prefix(label))
        .map(str::to_owned);
    let sent = shown["apply"]["items"][0]["body"]["due_on"].clone();
    (line, sent)
}

async fn due(item: Value) -> (Option<String>, Value) {
    due_by(get(default_due), "Vencimento: ", item).await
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
        shown_and_sent("27/03/2026", "2026-03-27")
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
        shown_and_sent("20/03/2026", "2026-03-20")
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

    assert_eq!(shown, (Some("20/03/2026".to_owned()), Value::Null));
}

#[tokio::test]
async fn without_a_term_a_price_agreed_later_is_due_on_the_operations_own_day() {
    for item in [
        update(
            "finance_purchase_update",
            PURCHASE,
            json!({ "spot_price": { "board_price_id": null } }),
        ),
        update(
            "finance_sale_update",
            WAITING,
            json!({ "price_per_sack": 6_500 }),
        ),
    ] {
        assert_eq!(
            due_by(get(no_term), "Vencimento: ", item).await,
            shown_and_sent("10/03/2026", "2026-03-10")
        );
    }
}

fn split(id: &str, contracts: &[&str], price: Value) -> Value {
    let lines: Vec<Value> = contracts
        .iter()
        .map(|contract| json!({ "contract_id": contract, "quantity": 240_000 }))
        .collect();
    update(
        "finance_sale_allocations_set",
        id,
        json!({ "version": 3, "allocations": lines, "remainder_price_per_sack": price }),
    )
}

/// The API takes no date in a split: the preview shows the one it will give.
#[tokio::test]
async fn a_split_shows_when_the_part_without_a_contract_is_due() {
    for (id, contracts, price, expected) in [
        (WAITING, vec![], json!(6_500), Some("20/03/2026")),
        (PRICED, vec![CONTRACT], json!(6_500), Some("31/03/2026")),
        (ON_ONE, vec![], json!(6_500), Some("10/03/2026")),
        (ON_ONE, vec![CONTRACT], json!(6_500), Some("20/03/2026")),
        (ON_TWO, vec![OTHER], json!(6_500), Some("10/03/2026")),
        (ON_TWO, vec![], json!(6_500), Some("20/03/2026")),
        (ON_TWO, vec![OTHER], Value::Null, None),
        (WITHOUT_BUYER, vec![], json!(6_500), None),
    ] {
        let item = split(id, &contracts, price);
        assert_eq!(
            due_by(
                get(default_due),
                "Vencimento da parte sem contrato: ",
                item.clone()
            )
            .await,
            (expected.map(str::to_owned), Value::Null),
            "{item}"
        );
    }
}

#[tokio::test]
async fn a_date_that_cannot_be_read_is_said_and_not_sent() {
    for item in [
        purchase(json!({ "spot_price": { "board_price_id": null } })),
        update(
            "finance_sale_update",
            WAITING,
            json!({ "price_per_sack": 6_500 }),
        ),
        split(WAITING, &[], json!(6_500)),
    ] {
        let failing = get(|| async { StatusCode::INTERNAL_SERVER_ERROR });
        assert_eq!(
            due_by(failing, "Não consegui ver o vencimento; ", item).await,
            (
                Some("confira na conta depois de gravar.".to_owned()),
                Value::Null
            )
        );
    }
}
