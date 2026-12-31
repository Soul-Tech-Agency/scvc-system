//! CON-P1 (user, 2026-12-29): the previews of `finance_sale_update` and
//! `finance_sale_allocations_set` say by how much a load passes each contract, and only then does
//! the write carry `confirm_over_contract`.

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const FREE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d0";
const PLACED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d1";
const CONTRACT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d2";
const DENIED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d3";
const BY_VALUE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d4";
const OTHER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d5";
const UNREAD: &str = "Não foi possível conferir a quantidade do contrato agora. Se a carga passar do contrato, ela não será lançada.";

const fn sc(sacks: i64) -> i64 {
    sacks * 60_000
}

/// Contract 015 has 1,000 sacas and 700 delivered, 350 of them the load `PLACED`; both loads
/// have 350 sacas.
async fn server() -> super::Server {
    server_with(|resource| {
        write_api(resource, Shared::default())
            .route(
                "/sales/{id}",
                get(|Path(id): Path<String>| async move {
                    let allocations = if id == PLACED {
                        json!([{ "contract_id": CONTRACT, "quantity": sc(350) }])
                    } else {
                        json!([])
                    };
                    Json(json!({ "data": {
                        "id": id, "version": 3, "quantity": sc(350), "allocations": allocations,
                    } }))
                }),
            )
            .route(
                "/contracts/{id}",
                get(|Path(id): Path<String>| async move {
                    if id == DENIED {
                        return StatusCode::FORBIDDEN.into_response();
                    }
                    let quantity = if id == BY_VALUE {
                        Value::Null
                    } else {
                        json!(sc(1_000))
                    };
                    Json(json!({ "data": {
                        "id": id, "number": "015", "quantity": quantity, "delivered": sc(700),
                        "pricing": "fixed", "price_per_sack": 11_000,
                    } }))
                    .into_response()
                }),
            )
    })
    .await
}

fn edit(sale: &str, body: Value) -> Value {
    json!({ "operation_id": "finance_sale_update", "path_params": { "id": sale }, "body": body })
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

fn line(shown: &Value, index: usize) -> Option<&str> {
    shown["items"][index]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|line| line.contains("contrato"))
}

fn flag(shown: &Value, index: usize) -> Option<&Value> {
    shown["apply"]["items"][index]["body"].get("confirm_over_contract")
}

#[tokio::test]
async fn a_load_past_its_contract_shows_the_excess_and_is_confirmed() {
    let server = server().await;

    let shown = preview(
        &server,
        json!([edit(FREE, json!({ "contract_id": CONTRACT }))]),
    )
    .await;

    assert_eq!(
        line(&shown, 0),
        Some(
            "Acima do contrato: esta carga passa a quantidade do contrato 015 em 3.000 kg (50,00 sc). Ao confirmar, a carga é lançada mesmo assim."
        )
    );
    assert_eq!(flag(&shown, 0), Some(&json!(true)));
}

#[tokio::test]
async fn the_models_flag_is_dropped_when_the_preview_shows_no_excess() {
    let server = server().await;

    for (sale, body, expected) in [
        (PLACED, json!({ "contract_id": CONTRACT }), None),
        (FREE, json!({ "contract_id": BY_VALUE }), None),
        (FREE, json!({ "price_per_sack": 6_500 }), None),
        (FREE, json!({ "contract_id": DENIED }), Some(UNREAD)),
    ] {
        let mut sent = body.clone();
        sent["confirm_over_contract"] = json!(true);
        let shown = preview(&server, json!([edit(sale, sent)])).await;
        assert_eq!(line(&shown, 0), expected, "{body}");
        assert_eq!(flag(&shown, 0), None, "{body}");
    }
}

#[tokio::test]
async fn a_load_that_leaves_the_contract_makes_room_for_the_next_one_of_the_batch() {
    let server = server().await;

    let shown = preview(
        &server,
        json!([
            edit(PLACED, json!({ "price_per_sack": 6_500 })),
            edit(FREE, json!({ "contract_id": CONTRACT })),
        ]),
    )
    .await;

    assert_eq!(line(&shown, 1), None);
    assert_eq!(flag(&shown, 1), None);
}

#[tokio::test]
async fn a_purchase_past_its_contract_shows_the_price_of_each_part() {
    let server = server().await;
    let purchase = |quantity: i64, price: Value| {
        json!({
            "operation_id": "finance_purchase_register",
            "body": {
                "producer_id": OTHER, "product_id": OTHER, "quantity": quantity,
                "purchased_on": "2026-11-16", "contract": { "contract_id": CONTRACT },
                "price_per_sack": price,
            },
        })
    };

    let pinned = |shown: &Value, index: usize| {
        shown["apply"]["items"][index]["body"]["over_contract_quantity"].clone()
    };

    for (quantity, price, prices, above) in [
        (sc(400), Value::Null, "", Value::Null),
        (sc(400), json!(11_000), "", Value::Null),
        (
            sc(400),
            json!(12_000),
            " Ficam 300,00 sc a R$ 110,00 (preço do contrato) e 100,00 sc a R$ 120,00: total R$ 45.000,00.",
            json!(sc(100)),
        ),
    ] {
        let shown = preview(&server, json!([purchase(quantity, price)])).await;
        assert_eq!(
            warnings(&shown),
            [format!(
                "Acima do contrato 015: esta compra passa a quantidade em 100,00 sc.{prices} Ao confirmar, a compra é lançada mesmo assim."
            )]
        );
        assert_eq!(flag(&shown, 0), Some(&json!(true)));
        assert_eq!(pinned(&shown, 0), above);
    }

    let batch = [sc(400), sc(50)].map(|quantity| purchase(quantity, json!(12_000)));
    let shown = preview(&server, json!(batch)).await;
    assert_eq!(pinned(&shown, 1), json!(sc(50)));

    let shown = preview(&server, json!([purchase(sc(300), Value::Null)])).await;
    assert_eq!(warnings(&shown), Vec::<&str>::new());
    assert_eq!(flag(&shown, 0), None);
}

fn split(parts: &[(&str, i64)]) -> Value {
    let allocations: Vec<Value> = parts
        .iter()
        .map(|(contract, quantity)| json!({ "contract_id": contract, "quantity": quantity }))
        .collect();
    json!({
        "operation_id": "finance_sale_allocations_set",
        "path_params": { "id": FREE },
        "body": { "version": 3, "allocations": allocations, "confirm_over_contract": true },
    })
}

fn warnings(shown: &Value) -> Vec<&str> {
    shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| line.starts_with("Acima do contrato") || *line == UNREAD)
        .collect()
}

#[tokio::test]
async fn a_split_part_past_its_contract_shows_the_excess_and_is_confirmed() {
    let server = server().await;

    let shown = preview(&server, json!([split(&[(CONTRACT, sc(350))])])).await;

    assert_eq!(
        warnings(&shown),
        [
            "Acima do contrato: esta carga passa a quantidade do contrato 015 em 3.000 kg (50,00 sc). Ao confirmar, a carga é lançada mesmo assim."
        ]
    );
    assert_eq!(flag(&shown, 0), Some(&json!(true)));
}

#[tokio::test]
async fn a_split_part_that_fills_its_contract_exactly_is_not_confirmed() {
    let server = server().await;

    let shown = preview(&server, json!([split(&[(CONTRACT, sc(300))])])).await;

    assert_eq!(warnings(&shown), Vec::<&str>::new());
    assert_eq!(flag(&shown, 0), None);
}

#[tokio::test]
async fn only_the_part_past_its_contract_is_shown() {
    let server = server().await;

    let shown = preview(
        &server,
        json!([split(&[(OTHER, sc(30)), (CONTRACT, sc(320))])]),
    )
    .await;

    assert_eq!(
        warnings(&shown),
        [
            "Acima do contrato: esta carga passa a quantidade do contrato 015 em 1.200 kg (20,00 sc). Ao confirmar, a carga é lançada mesmo assim."
        ]
    );
    assert_eq!(flag(&shown, 0), Some(&json!(true)));
}

#[tokio::test]
async fn a_split_with_a_contract_that_cannot_be_read_is_not_confirmed() {
    let server = server().await;

    let shown = preview(
        &server,
        json!([split(&[(DENIED, sc(30)), (CONTRACT, sc(320))])]),
    )
    .await;

    assert_eq!(warnings(&shown), [UNREAD]);
    assert_eq!(flag(&shown, 0), None);
}
