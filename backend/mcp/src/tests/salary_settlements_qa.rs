//! QA (Gabarito) for #74 S2-mcp, ADR 0015 Delta A.9: the salary line through
//! the real preview path, each case with its negative. Complements
//! `salary_settlements`. Every assertion about the wording goes through
//! `kind_of` (the only place that knows the texts), so a wording change from
//! the Designer's final texts touches that function and nothing else.

use std::sync::Arc;

use axum::extract::Path;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{SALARY_TITLE, SALE_TITLE, Shared, write_api};
use super::{FULL, server_with};
use crate::corrections::{
    SALARY_REOPENED, SALARY_REOPENED_BY_UPDATE, SALARY_SETTLED, SALARY_SETTLED_BY_UPDATE,
};

const MANUAL_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000020";
/// Each title has one settlement of R$ 3,00 on installment 1 (R$ 10,00, R$ 10,00 open in the fake).
const SETTLEMENT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e1";
const SALARY_SETTLEMENT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000e2";

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Salary {
    /// A register that leaves the installment paid.
    SettledByRegister,
    /// A correction that leaves the installment paid.
    SettledByUpdate,
    /// A correction that gives the installment an open amount again.
    ReopenedByUpdate,
    /// An estorno.
    ReopenedByEstorno,
}

/// The only place that maps a preview line to the salary effect it states.
fn kind_of(line: &str) -> Option<Salary> {
    [
        (SALARY_SETTLED, Salary::SettledByRegister),
        (SALARY_SETTLED_BY_UPDATE, Salary::SettledByUpdate),
        (SALARY_REOPENED_BY_UPDATE, Salary::ReopenedByUpdate),
        (SALARY_REOPENED, Salary::ReopenedByEstorno),
    ]
    .into_iter()
    .find(|(text, _)| *text == line)
    .map(|(_, kind)| kind)
}

fn effects(item: &Value) -> Vec<Salary> {
    item["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|line| kind_of(line.as_str().unwrap()))
        .collect()
}

async fn server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        write_api(resource, shared)
            .route(
                "/accounts/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": "Banco A", "balance": 500_000 } }))
                }),
            )
            .route(
                "/settlements/{id}",
                get(|Path(id): Path<String>| async move {
                    let title = if id == SALARY_SETTLEMENT {
                        SALARY_TITLE
                    } else {
                        MANUAL_TITLE
                    };
                    Json(json!({ "data": {
                        "id": id, "title_id": title, "installment_number": 1, "kind": "payment",
                        "account_id": ACCOUNT, "account_name": "Banco A",
                        "amount": 300, "interest": 0, "discount": 0, "net": 300,
                        "settled_on": "2026-10-20", "deleted_at": null,
                    } }))
                }),
            )
    })
    .await;
    (server, ledger)
}

async fn preview(server: &super::Server, items: Value) -> Value {
    let (error, text) = server
        .call_as(FULL, "preview_write", json!({ "items": items }))
        .await;
    let answer: Value = serde_json::from_str(&text).unwrap_or(Value::String(text));
    assert!(!error, "{answer}");
    answer
}

fn register(title: &str, amount: i64) -> Value {
    json!({
        "operation_id": "finance_settlement_register",
        "body": {
            "title_id": title, "installment_number": 1, "account_id": ACCOUNT,
            "amount": amount, "interest": 0, "discount": 0, "settled_on": "2026-11-09",
        },
    })
}

fn correct(id: &str, body: Value) -> Value {
    json!({ "operation_id": "finance_settlement_update", "path_params": { "id": id }, "body": body })
}

fn remove(id: &str) -> Value {
    json!({ "operation_id": "finance_settlement_remove", "path_params": { "id": id }, "body": { "reason": "Lançada em duplicidade." } })
}

fn item_effects(answer: &Value) -> Vec<Vec<Salary>> {
    answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(effects)
        .collect()
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn a_register_over_the_open_amount_still_settles_and_one_cent_short_does_not() {
    let (server, _) = server().await;

    let over = preview(&server, json!([register(SALARY_TITLE, 1001)])).await;
    let exact = preview(&server, json!([register(SALARY_TITLE, 1000)])).await;
    let short = preview(&server, json!([register(SALARY_TITLE, 999)])).await;

    assert_eq!(
        item_effects(&over),
        vec![vec![Salary::SettledByRegister]],
        "{over}"
    );
    assert_eq!(
        item_effects(&exact),
        vec![vec![Salary::SettledByRegister]],
        "{exact}"
    );
    assert_eq!(item_effects(&short), vec![Vec::<Salary>::new()], "{short}");
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn a_second_register_after_the_installment_is_settled_adds_no_line() {
    let (server, _) = server().await;

    let answer = preview(
        &server,
        json!([register(SALARY_TITLE, 1000), register(SALARY_TITLE, 100)]),
    )
    .await;

    assert_eq!(
        item_effects(&answer),
        vec![vec![Salary::SettledByRegister], vec![]],
        "{answer}"
    );
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn a_batch_mixing_titles_puts_the_line_only_on_the_salary_items() {
    let (server, _) = server().await;

    let answer = preview(
        &server,
        json!([
            register(MANUAL_TITLE, 1000),
            register(SALARY_TITLE, 1000),
            register(SALE_TITLE, 1000),
        ]),
    )
    .await;

    assert_eq!(
        item_effects(&answer),
        vec![vec![], vec![Salary::SettledByRegister], vec![],],
        "{answer}"
    );
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn an_estorno_alone_states_the_reopening_only_for_the_salary_title() {
    let (server, _) = server().await;

    let salary = preview(&server, json!([remove(SALARY_SETTLEMENT)])).await;
    let manual = preview(&server, json!([remove(SETTLEMENT)])).await;

    assert_eq!(
        item_effects(&salary),
        vec![vec![Salary::ReopenedByEstorno]],
        "{salary}"
    );
    assert_eq!(
        item_effects(&manual),
        vec![Vec::<Salary>::new()],
        "{manual}"
    );
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn a_salary_correction_that_does_not_move_the_open_amount_has_no_line() {
    let (server, _) = server().await;

    for body in [
        json!({ "interest": 50 }),
        json!({ "discount": 10 }),
        json!({ "settled_on": "2026-10-21" }),
        json!({ "amount": 300 }),
    ] {
        let answer = preview(&server, json!([correct(SALARY_SETTLEMENT, body.clone())])).await;
        assert_eq!(
            item_effects(&answer),
            vec![Vec::<Salary>::new()],
            "{body}: {answer}"
        );
    }
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn a_correction_past_the_open_amount_settles_and_a_correction_to_exactly_zero_open_too() {
    let (server, _) = server().await;

    // open is 1000 before: 300 -> 1300 leaves 0; 300 -> 1500 leaves -200.
    for amount in [1300, 1500] {
        let answer = preview(
            &server,
            json!([correct(SALARY_SETTLEMENT, json!({ "amount": amount }))]),
        )
        .await;
        assert_eq!(
            item_effects(&answer),
            vec![vec![Salary::SettledByUpdate]],
            "{amount}: {answer}"
        );
    }
    let answer = preview(
        &server,
        json!([correct(SALARY_SETTLEMENT, json!({ "amount": 1299 }))]),
    )
    .await;
    assert_eq!(
        item_effects(&answer),
        vec![Vec::<Salary>::new()],
        "{answer}"
    );
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn the_salary_line_is_in_the_registered_summary_and_changes_the_confirmation() {
    let (server, ledger) = server().await;

    preview(&server, json!([register(SALARY_TITLE, 1000)])).await;
    preview(&server, json!([register(MANUAL_TITLE, 1000)])).await;

    let registered = ledger.lock().unwrap().previews.clone();
    let texts: Vec<String> = registered.iter().map(|entry| entry.to_string()).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(texts[0].contains(SALARY_SETTLED), "{}", texts[0]);
    assert!(!texts[1].contains(SALARY_SETTLED), "{}", texts[1]);
}
