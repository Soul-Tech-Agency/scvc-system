//! What the assistant shows when it registers a payment, and an account's
//! opening balance (AC-32, AC-36). It corrects no payment and no lançamento.
//! The API is faked.

use std::sync::Arc;

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{FULL, server_with};

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const SICREDI: &str = "0190a8a8-7b1c-7c3e-8f00-000000000021";
const CAIXA: &str = "0190a8a8-7b1c-7c3e-8f00-000000000022";
const CARD: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c1";
const CREDIT_CARD: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c3";
const DUE: &str = "Atenção: a data do pagamento é igual ao vencimento da parcela (10/11/2026). Confira no extrato do banco se o dinheiro entrou ou saiu nesse dia.";

fn account_name(id: &str) -> &'static str {
    match id {
        SICREDI => "Sicredi PJ",
        CAIXA => "Caixa",
        _ => "Banco A",
    }
}

async fn server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        write_api(resource, shared)
            .route(
                "/accounts/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": {
                        "id": id, "name": account_name(&id), "balance": 500_000,
                        "has_transactions": true, "opening_balance": 100_000,
                    } }))
                }),
            )
            .route(
                "/cards/{id}",
                get(|Path(id): Path<String>| async move {
                    let name = match id.as_str() {
                        CARD => "Cartão da oficina",
                        CREDIT_CARD => "Cartão de crédito",
                        _ => return Err(StatusCode::NOT_FOUND),
                    };
                    let kind = if id == CREDIT_CARD { "credit" } else { "debit" };
                    Ok(Json(
                        json!({ "data": { "id": id, "kind": kind, "name": name } }),
                    ))
                }),
            )
    })
    .await;
    (server, ledger)
}

async fn call(server: &super::Server, tool: &str, arguments: Value) -> (bool, Value) {
    let (error, text) = server.call_as(FULL, tool, arguments).await;
    (
        error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

async fn preview(server: &super::Server, items: Value) -> (bool, Value) {
    call(server, "preview_write", json!({ "items": items })).await
}

fn lines(item: &Value) -> Vec<String> {
    item["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_register_names_the_payment_date_and_warns_on_the_due_date() {
    let (server, _) = server().await;
    let register = |day: &str| {
        json!({
            "operation_id": "finance_settlement_register",
            "body": {
                "title_id": TITLE, "installment_number": 1, "account_id": SICREDI,
                "amount": 100, "interest": 50, "discount": 0, "settled_on": day,
            },
        })
    };
    let (error, answer) = preview(&server, json!([register("2026-11-10")])).await;
    assert!(!error, "{answer}");
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Dá baixa de R$ 1,00 na parcela 1 de Produtor · Data do pagamento: 10/11/2026 · Conta: Sicredi PJ",
            DUE,
        ]
    );
    assert_eq!(
        answer["summary"][1],
        "Dá baixa em 1 parcela · 1 com a data igual ao vencimento"
    );
    assert_eq!(answer["summary"][2], "Sicredi PJ: o saldo sobe R$ 1,50");
    let (_, answer) = preview(
        &server,
        json!([register("2026-11-09"), register("2026-11-08")]),
    )
    .await;
    assert_eq!(answer["summary"][1], "Dá baixa em 2 parcelas");
    assert!(!answer.to_string().contains("Atenção:"));
    assert_eq!(
        answer["items"][1]["detail"]["open_after"], 800,
        "in sequence"
    );
}

#[tokio::test]
async fn a_register_shows_the_reason_before_it_is_confirmed() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_settlement_register",
            "body": {
                "title_id": TITLE, "installment_number": 1, "account_id": SICREDI,
                "amount": 100, "interest": 50, "settled_on": "2026-11-09",
                "adjustment_reason": "Peso do comprador",
            },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    let shown = lines(&answer["items"][0]);
    assert!(
        shown.iter().any(|line| line == "Motivo: Peso do comprador"),
        "{shown:?}"
    );
}

#[tokio::test]
async fn a_register_names_the_card_it_is_paid_with() {
    let (server, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_settlement_register",
            "body": {
                "title_id": TITLE, "installment_number": 1, "account_id": SICREDI,
                "amount": 100, "settled_on": "2026-11-09", "card_id": CARD,
            },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Dá baixa de R$ 1,00 na parcela 1 de Produtor · Data do pagamento: 09/11/2026 · Conta: Sicredi PJ",
            "Cartão: Cartão da oficina",
        ]
    );
}

#[tokio::test]
async fn what_was_already_paid_with_a_card_names_it_and_its_installments() {
    let (server, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([
            {
                "operation_id": "finance_transaction_register",
                "body": {
                    "account_id": SICREDI, "card_id": CARD, "installments": 3,
                    "direction": "out", "amount": 300, "occurred_on": "2026-11-09",
                    "description": "Peça", "category_id": CAIXA,
                },
            },
            {
                "operation_id": "finance_input_purchase_register",
                "body": {
                    "supplier_id": TITLE, "purchased_on": "2026-11-09", "category_id": CAIXA,
                    "items": [{ "product_id": TITLE, "quantity": 1_000, "cost": 300 }],
                    "paid_from": { "account_id": SICREDI, "card_id": CARD, "settled_on": "2026-11-09" },
                },
            },
        ]),
    )
    .await;
    assert!(!error, "{answer}");
    assert!(
        lines(&answer["items"][0]).contains(&"Cartão: Cartão da oficina · 3 parcelas".to_owned())
    );
    assert!(lines(&answer["items"][1]).contains(&"Cartão: Cartão da oficina".to_owned()));
}

#[tokio::test]
async fn no_money_goes_on_a_credit_card_while_the_screens_hide_it() {
    let (server, ledger) = server().await;
    let paid = json!({ "account_id": SICREDI, "card_id": CREDIT_CARD, "settled_on": "2026-11-09" });
    for item in [
        json!({
            "operation_id": "finance_settlement_register",
            "body": {
                "title_id": TITLE, "installment_number": 1, "account_id": SICREDI,
                "amount": 100, "settled_on": "2026-11-09", "card_id": CREDIT_CARD,
            },
        }),
        json!({
            "operation_id": "finance_transaction_register",
            "body": {
                "account_id": SICREDI, "card_id": CREDIT_CARD, "direction": "out", "amount": 300,
                "occurred_on": "2026-11-09", "description": "Peça", "category_id": CAIXA,
            },
        }),
        json!({
            "operation_id": "finance_input_purchase_register",
            "body": {
                "supplier_id": TITLE, "purchased_on": "2026-11-09", "category_id": CAIXA,
                "items": [{ "product_id": TITLE, "quantity": 1_000, "cost": 300 }],
                "paid_from": paid,
            },
        }),
    ] {
        let (error, answer) = preview(&server, json!([item])).await;
        assert!(error, "{answer}");
        assert!(
            answer
                .to_string()
                .contains(crate::enrichers::CREDIT_CARD_UNAVAILABLE),
            "{answer}"
        );
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn an_account_sent_as_the_card_is_refused() {
    let (server, ledger) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_settlement_register",
            "body": {
                "title_id": TITLE, "installment_number": 1, "account_id": SICREDI,
                "amount": 100, "settled_on": "2026-11-09", "card_id": SICREDI,
            },
        }]),
    )
    .await;
    assert!(error, "{answer}");
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn an_opening_balance_correction_says_every_balance_shifts() {
    let (server, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_account_update",
            "path_params": { "id": SICREDI },
            "body": { "opening_balance": 43_700 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert!(
        lines(&answer["items"][0])
            .contains(&"O saldo da conta e de todos os lançamentos muda em −R$ 563,00.".to_owned()),
        "{answer}"
    );
}

#[tokio::test]
async fn a_payment_and_a_lancamento_are_never_corrected_by_the_assistant() {
    let (server, ledger) = server().await;
    for id in ["finance_settlement_update", "finance_transaction_update"] {
        let (error, answer) = preview(
            &server,
            json!([{
                "operation_id": id, "path_params": { "id": TITLE },
                "body": { "version": 1, "amount": 100 },
            }]),
        )
        .await;
        assert!(error, "{id} {answer}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn the_register_gives_the_payment_date_guidance() {
    let (server, _) = server().await;
    let (error, described) = call(
        &server,
        "describe_operation",
        json!({ "operation_id": "finance_settlement_register", "company_id": super::COMPANY }),
    )
    .await;
    assert!(!error, "{described}");
    assert!(
        described["description"]
            .as_str()
            .unwrap()
            .ends_with("The settlement date is the payment date (see `settled_on`)."),
        "{described}"
    );
    assert!(
        described["body"]["properties"]["settled_on"]["description"]
            .as_str()
            .unwrap()
            .contains("\"A data da baixa é a data do pagamento: o dia em que o dinheiro entrou ou saiu da conta (PIX, transferência, boleto), como no extrato do banco. Não é a data de emissão da nota nem o vencimento da parcela.\""),
        "{described}"
    );
}
