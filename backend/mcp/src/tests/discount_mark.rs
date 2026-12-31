//! A moisture mark that also reaches the tickets already received: the person confirms how many
//! change, and the write carries the numbers shown, never the model's. The API is faked.

use std::collections::HashMap;

use axum::extract::Query;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};
use crate::discount_mark::UPDATE;

const CODE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000270";
const LABEL: &str = "Atualizar apelido de desconto";

/// What is registered for the person's confirmation. The API counts only for a code that ends up
/// marked.
async fn confirmation(marked: bool, count: (i64, i64), body: Value) -> Value {
    let ledger = Shared::default();
    let previews = ledger.clone();
    let server = server_with(move |resource| {
        write_api(resource, previews)
            .route(
                "/discount-aliases/{id}",
                get(move || async move {
                    Json(json!({ "data": { "id": CODE, "name": "Umidade", "moisture": marked } }))
                }),
            )
            .route(
                "/discount-aliases/{id}/received-tickets",
                get(
                    move |Query(query): Query<HashMap<String, String>>| async move {
                        let (tickets, two) = match query["moisture"].as_str() {
                            "true" => count,
                            _ => (0, 0),
                        };
                        Json(json!({ "data": { "tickets": tickets, "with_two_moistures": two } }))
                    },
                ),
            )
    })
    .await;
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [
                { "operation_id": UPDATE, "path_params": { "id": CODE }, "body": body },
            ] }),
        )
        .await;
    assert!(!is_error, "{text}");
    ledger.lock().unwrap().previews[0][0].clone()
}

#[tokio::test]
async fn the_person_confirms_how_many_received_tickets_change_and_not_the_number_of_the_model() {
    for (tickets, said) in [
        (
            200,
            "Isto muda a secagem e a taxa de 200 tickets já lançados.",
        ),
        (1, "Isto muda a secagem e a taxa de 1 ticket já lançado."),
        (0, "Nenhum ticket já lançado muda."),
    ] {
        let item = confirmation(
            false,
            (tickets, 0),
            json!({ "moisture": true, "received_tickets": 7 }),
        )
        .await;

        assert_eq!(item["summary"], json!([LABEL, said]));
        assert_eq!(
            item["body"],
            json!({
                "moisture": true,
                "received_tickets": tickets,
                "received_with_two_moistures": 0,
            })
        );
    }
}

#[tokio::test]
async fn the_person_confirms_how_many_are_left_with_two_moistures_with_the_mark_the_code_has() {
    for (count, said) in [
        (
            (200, 3),
            "3 deles ficam com duas umidades e deixam de ser cobrados.",
        ),
        (
            (200, 1),
            "1 deles fica com duas umidades e deixa de ser cobrado.",
        ),
        ((1, 1), "Ele fica com duas umidades e deixa de ser cobrado."),
    ] {
        let item = confirmation(true, count, json!({ "received_tickets": count.0 })).await;

        assert_eq!(item["summary"][2], said);
        assert_eq!(
            item["body"],
            json!({ "received_tickets": count.0, "received_with_two_moistures": count.1 })
        );
    }
}

#[tokio::test]
async fn a_mark_only_for_the_next_tickets_counts_nothing() {
    let body = json!({ "moisture": true });

    let item = confirmation(false, (200, 3), body.clone()).await;

    assert_eq!(item["summary"], json!([LABEL]));
    assert_eq!(item["body"], body);
}
