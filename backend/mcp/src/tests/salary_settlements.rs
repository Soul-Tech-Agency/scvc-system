//! ADR 0015 Change 1 Delta A.9, S-1: a settlement's register or removal
//! on a title of origin `employee_payment` states its effect on
//! employees' pay; other origins get no line. The API is faked.

use std::sync::Arc;

use axum::extract::Path;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{SALARY_TITLE, SALE_TITLE, Shared, UNDONE_TITLE, write_api};
use super::{FULL, server_with};

const MANUAL_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
/// The texts of `assistant-texts.md` 15.5 (`build/design-74-salary-on-settlement` @ 8a4e0945), word for word.
const SALARY_SETTLED: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, com esta baixa a parcela fica paga, e o sistema pode lançar desde já os salários dos próximos meses (até dois).";
const SALARY_REOPENED: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, ao estornar esta baixa a parcela volta a ter valor em aberto. Se ela ficar sem nenhuma baixa, registrar um pagamento do tipo Salário para o mesmo mês cancela este salário.";
const ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000020";
const DUE: &str = "Atenção: a data do pagamento é igual ao vencimento da parcela (10/11/2026). Confira no extrato do banco se o dinheiro entrou ou saiu nesse dia.";

/// Two settlements per title, of R$ 3,00 and R$ 2,00, on its installment 1.
const SETTLEMENTS: [(&str, &str, i64); 8] = [
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d1", MANUAL_TITLE, 300),
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d2", MANUAL_TITLE, 200),
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d3", SALE_TITLE, 300),
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d4", SALE_TITLE, 200),
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d5", SALARY_TITLE, 300),
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d6", SALARY_TITLE, 200),
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d7", UNDONE_TITLE, 300),
    ("0190a8a8-7b1c-7c3e-8f00-0000000000d8", UNDONE_TITLE, 200),
];

fn settlements_of(title: &str) -> (&'static str, &'static str) {
    let mut ids = SETTLEMENTS
        .iter()
        .filter(|(_, owner, _)| *owner == title)
        .map(|(id, _, _)| *id);
    (ids.next().unwrap(), ids.next().unwrap())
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
                    let (_, title, amount) = SETTLEMENTS
                        .iter()
                        .find(|(settlement, _, _)| *settlement == id)
                        .copied()
                        .unwrap_or(("", MANUAL_TITLE, 300));
                    Json(json!({ "data": {
                        "id": id, "title_id": title, "installment_number": 1, "kind": "payment",
                        "account_id": ACCOUNT, "account_name": "Banco A",
                        "amount": amount, "interest": 0, "discount": 0, "net": amount,
                        "settled_on": "2026-10-20", "deleted_at": null,
                    } }))
                })
                .delete(|| async {
                    (
                        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": {
                            "code": "invalid", "message": "Recarregue a página.", "field": "to_correct",
                        } })),
                    )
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

fn register(title: &str, amount: i64, day: &str) -> Value {
    json!({
        "operation_id": "finance_settlement_register",
        "body": {
            "title_id": title, "installment_number": 1, "account_id": ACCOUNT,
            "amount": amount, "interest": 0, "discount": 0, "settled_on": day,
        },
    })
}

fn remove(id: &str) -> Value {
    json!({ "operation_id": "finance_settlement_remove", "path_params": { "id": id }, "body": { "reason": "Lançada em duplicidade." } })
}

fn lines(item: &Value) -> Vec<String> {
    item["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap().to_owned())
        .collect()
}

fn salary_lines(item: &Value) -> Vec<String> {
    lines(item)
        .into_iter()
        .filter(|line| line.starts_with("Pagamento a funcionário"))
        .collect()
}

#[tokio::test]
async fn a_full_scope_refuses_settlements_of_a_salary_payable() {
    let (server, ledger) = server().await;
    let (settlement, _) = settlements_of(SALARY_TITLE);
    for item in [
        register(SALARY_TITLE, 1000, "2026-11-10"),
        remove(settlement),
    ] {
        let (error, text) = server
            .call_as(FULL, "preview_write", json!({ "items": [item] }))
            .await;
        assert!(error, "{text}");
        assert!(text.contains(crate::privacy::UNAVAILABLE), "{text}");
        assert!(!text.contains("Pagamento a funcionário"), "{text}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_full_scope_never_reads_a_salary_payable_or_its_settlements() {
    let (server, _) = server().await;
    let (salary_settlement, _) = settlements_of(SALARY_TITLE);
    let (manual_settlement, _) = settlements_of(MANUAL_TITLE);
    for arguments in [
        json!({ "operation_id": "finance_title_get", "path": { "id": SALARY_TITLE } }),
        json!({ "operation_id": "finance_settlement_get", "path": { "id": salary_settlement } }),
        json!({ "operation_id": "finance_title_list", "query": { "origin": "employee_payment" } }),
        json!({ "operation_id": "finance_title_list", "query": { "payroll": true } }),
        json!({ "operation_id": "finance_title_list", "query": { "payroll": "true" } }),
    ] {
        let (error, text) = server.call_as(FULL, "read", arguments.clone()).await;
        assert!(error, "{arguments} {text}");
    }
    for arguments in [
        json!({ "operation_id": "finance_title_get", "path": { "id": MANUAL_TITLE } }),
        json!({ "operation_id": "finance_settlement_get", "path": { "id": manual_settlement } }),
    ] {
        let (error, text) = server.call_as(FULL, "read", arguments.clone()).await;
        assert!(!error, "{arguments} {text}");
    }
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn a_register_that_completes_a_salary_installment_states_the_next_months() {
    let (server, ledger) = server().await;

    let answer = preview(&server, json!([register(SALARY_TITLE, 1000, "2026-11-10")])).await;

    let item = &answer["items"][0];
    let shown = lines(item);
    let at = shown.iter().position(|line| line == SALARY_SETTLED);
    assert!(at.is_some(), "{item}");
    assert_eq!(shown.len(), at.unwrap() + 2, "{item}");
    assert_eq!(
        shown[at.unwrap() + 1],
        DUE,
        "the line goes before the due line"
    );
    assert!(
        shown[at.unwrap() - 1].starts_with("Dá baixa de R$ 10,00"),
        "{item}"
    );
    let registered = json!(ledger.lock().unwrap().previews).to_string();
    assert!(
        registered.contains(SALARY_SETTLED),
        "the registered summary carries the line"
    );
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn a_register_on_another_origin_or_a_partial_one_has_no_salary_line() {
    let (server, _) = server().await;
    for title in [MANUAL_TITLE, SALE_TITLE] {
        let answer = preview(&server, json!([register(title, 1000, "2026-11-09")])).await;
        assert!(
            salary_lines(&answer["items"][0]).is_empty(),
            "{title}: {answer}"
        );
    }

    let answer = preview(&server, json!([register(SALARY_TITLE, 999, "2026-11-09")])).await;
    assert!(salary_lines(&answer["items"][0]).is_empty(), "{answer}");

    let answer = preview(&server, json!([register(SALARY_TITLE, 1000, "2026-11-09")])).await;
    assert_eq!(salary_lines(&answer["items"][0]), vec![SALARY_SETTLED]);
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn the_register_that_completes_the_installment_in_a_batch_carries_the_line() {
    let (server, _) = server().await;

    let answer = preview(
        &server,
        json!([
            register(SALARY_TITLE, 600, "2026-11-08"),
            register(SALARY_TITLE, 400, "2026-11-09"),
        ]),
    )
    .await;

    assert!(salary_lines(&answer["items"][0]).is_empty(), "{answer}");
    assert_eq!(
        salary_lines(&answer["items"][1]),
        vec![SALARY_SETTLED],
        "{answer}"
    );
}

#[tokio::test]
#[ignore = "AC-8c (#111): settlements of an employee's pay are refused; restore when AC-8c is reverted"]
async fn an_estorno_of_a_salary_settlement_always_states_the_replacement() {
    let (server, _) = server().await;
    let (first, _) = settlements_of(SALARY_TITLE);

    let answer = preview(&server, json!([remove(first)])).await;

    let item = &answer["items"][0];
    let shown = lines(item);
    let estorna = shown
        .iter()
        .position(|line| line.starts_with("Estorna a baixa de R$ 3,00"))
        .unwrap();
    assert_eq!(shown[estorna + 1], SALARY_REOPENED, "{item}");
    assert_eq!(salary_lines(item), vec![SALARY_REOPENED]);

    for title in [MANUAL_TITLE, SALE_TITLE] {
        let (first, _) = settlements_of(title);
        let answer = preview(&server, json!([remove(first)])).await;
        assert!(
            salary_lines(&answer["items"][0]).is_empty(),
            "{title}: {answer}"
        );
    }
}

#[tokio::test]
async fn the_estorno_of_an_undone_purchases_payment_says_that_no_other_comes_next() {
    let (server, ledger) = server().await;
    let (settlement, _) = settlements_of(UNDONE_TITLE);
    let stated = |to_correct: bool| {
        let mut item = remove(settlement);
        item["body"]["to_correct"] = json!(to_correct);
        item
    };

    for item in [remove(settlement), stated(true)] {
        let (error, text) = server
            .call_as(FULL, "preview_write", json!({ "items": [item] }))
            .await;
        assert!(error, "{text}");
        assert!(text.contains("to_correct: false"), "{text}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());

    let answer = preview(&server, json!([stated(false)])).await;
    assert!(
        lines(&answer["items"][0])
            .iter()
            .any(|line| line.starts_with("Estorna a baixa de R$ 3,00")),
        "{answer}"
    );
}

#[test]
fn the_bill_of_an_undone_sale_closes_too_and_a_live_one_never_does() {
    for origin in [
        "purchase",
        "input_purchase",
        "withdrawal",
        "sale",
        "sale_allocation",
    ] {
        for (status, closes) in [(json!("reverted"), true), (Value::Null, false)] {
            let title = json!({ "origin": origin, "origin_status": status });
            assert_eq!(
                crate::enrichers::closes_when_reversed(&title),
                closes,
                "{title}"
            );
        }
    }
}

/// A freight's bill never says that its purchase was undone: only the API knows, on saving.
#[tokio::test]
async fn a_refusal_over_to_correct_names_the_field_to_the_assistant() {
    let (server, _) = server().await;
    let (settlement, _) = settlements_of(MANUAL_TITLE);
    let shown = preview(&server, json!([remove(settlement)])).await;

    let (error, text) = server
        .call_as(FULL, "apply_confirmed", shown["apply"].clone())
        .await;

    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer["items"][0]["code"], "invalid", "{answer}");
    assert_eq!(
        answer["items"][0]["hint"],
        crate::enrichers::REVERSAL_MUST_SAY
    );
}
