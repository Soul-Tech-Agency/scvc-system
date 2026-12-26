//! ADR 0022 (finance entry correction) on the assistant's side: S4 batches of
//! `finance_settlement_update`, AC-32/AC-36 on register and correction, the
//! transaction and account previews. Contract: `backend/openapi.json` as built
//! in `be-finance-entry-correction`; the API is faked.

use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{FULL, server_with};

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000020";
const SICREDI: &str = "0190a8a8-7b1c-7c3e-8f00-000000000021";
const CAIXA: &str = "0190a8a8-7b1c-7c3e-8f00-000000000022";
const FIRST: &str = "0190a8a8-7b1c-7c3e-8f00-000000000071";
const SECOND: &str = "0190a8a8-7b1c-7c3e-8f00-000000000072";
const MANUAL: &str = "0190a8a8-7b1c-7c3e-8f00-000000000081";
const TRANSFER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000082";
const CATEGORY: &str = "0190a8a8-7b1c-7c3e-8f00-000000000091";
const OFFSET_ONE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000074";
const BIDI: &str = "0190a8a8-7b1c-7c3e-8f00-000000000083";
const CARD: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c1";
const OTHER_CARD: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c2";
const CREDIT_CARD: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c3";
const WITH_CARD: &str = "0190a8a8-7b1c-7c3e-8f00-000000000075";
const PLANTING: &str = "0190a8a8-7b1c-7c3e-8f00-000000000092";
const TITLE_LINE: &str = "  Id da conta a pagar/receber: 0190a8a8-7b1c-7c3e-8f00-000000000012";
const EXCEEDS: &str = "O valor passa do que falta pagar desta parcela.";
const EXPIRED_DAY: &str = "2026-01-03";
const EXPIRED: &str = "A confirmação expirou. Gere uma nova prévia.";
const DUE: &str = "Atenção: a data do pagamento é igual ao vencimento da parcela (10/11/2026). Confira no extrato do banco se o dinheiro entrou ou saiu nesse dia.";

type Sent = Arc<Mutex<Vec<(String, Value, String)>>>;

fn account_name(id: &str) -> &'static str {
    match id {
        SICREDI => "Sicredi PJ",
        CAIXA => "Caixa",
        _ => "Banco A",
    }
}

async fn server() -> (super::Server, Shared, Sent) {
    let ledger = Shared::default();
    let sent = Sent::default();
    let shared = Arc::clone(&ledger);
    let patches = Arc::clone(&sent);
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
                        OTHER_CARD => "Cartão do posto",
                        CREDIT_CARD => "Cartão de crédito",
                        _ => return Err(StatusCode::NOT_FOUND),
                    };
                    let kind = if id == CREDIT_CARD { "credit" } else { "debit" };
                    Ok(Json(json!({ "data": { "id": id, "kind": kind, "name": name } })))
                }),
            )
            .route(
                "/plantings/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": {
                        "id": id, "field_name": "Talhão\u{202e} 3", "harvest_name": "Safra 2026/27",
                    } }))
                }),
            )
            .route(
                "/categories/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": "Manutenção", "kind": "expense" } }))
                }),
            )
            .route(
                "/settlements/{id}",
                get(|Path(id): Path<String>| async move {
                    let (amount, day) = if id == FIRST { (300, "2026-10-20") } else { (200, "2026-10-21") };
                    let kind = if id == OFFSET_ONE { "offset" } else { "payment" };
                    let card = if id == WITH_CARD {
                        json!({ "id": CARD, "name": "Cartão da oficina", "kind": "debit" })
                    } else {
                        Value::Null
                    };
                    Json(json!({ "data": {
                        "id": id, "title_id": TITLE, "installment_number": 1, "kind": kind,
                        "account_id": ACCOUNT, "account_name": "Banco A",
                        "amount": amount, "interest": 0, "discount": 0, "net": amount,
                        "settled_on": day, "deleted_at": null, "card": card,
                    } }))
                })
                .patch(
                    move |headers: HeaderMap, Path(id): Path<String>, Json(body): Json<Value>| {
                        let sent = Arc::clone(&patches);
                        async move {
                            let header = headers
                                .get("assistant-confirmation")
                                .and_then(|value| value.to_str().ok())
                                .unwrap_or_default()
                                .to_owned();
                            sent.lock().unwrap().push((id.clone(), body.clone(), header));
                            if body["settled_on"] == "2026-01-01" {
                                return (
                                    StatusCode::CONFLICT,
                                    Json(json!({ "error": { "code": "conflict", "message": "Outra pessoa alterou esta conta. Leia de novo." } })),
                                )
                                    .into_response();
                            }
                            if body["settled_on"] == "2026-01-02" {
                                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                            }
                            if body["settled_on"] == EXPIRED_DAY {
                                return (
                                    StatusCode::CONFLICT,
                                    Json(json!({ "error": { "code": "confirmation_expired", "message": EXPIRED } })),
                                )
                                    .into_response();
                            }
                            if body["amount"].as_i64().is_some_and(|amount| amount > 400) {
                                return (
                                    StatusCode::UNPROCESSABLE_ENTITY,
                                    Json(json!({ "error": { "code": "settlement_exceeds_installment", "message": EXCEEDS } })),
                                )
                                    .into_response();
                            }
                            Json(json!({ "data": { "id": id } })).into_response()
                        }
                    },
                ),
            )
            .route(
                "/transactions/{id}",
                get(|Path(id): Path<String>| async move {
                    let data = if id == BIDI {
                        json!({
                            "id": id, "origin": "manual", "direction": "in",
                            "account_id": CAIXA, "account_name": "Cai\u{202e}xa",
                            "category_id": null, "category_name": "Vendas",
                            "planting_id": null, "planting_name": null,
                            "amount": 10_000, "occurred_on": "2026-10-10",
                            "description": "Venda\u{202e} de sobra", "version": 1,
                        })
                    } else if id == TRANSFER {
                        json!({
                            "id": id, "origin": "transfer", "direction": "in",
                            "account_id": CAIXA, "account_name": "Caixa",
                            "counterpart_account_id": SICREDI, "counterpart_account_name": "Sicredi PJ",
                            "amount": 500_000, "occurred_on": "2026-10-10", "description": "Retirada",
                            "version": 5,
                        })
                    } else {
                        json!({
                            "id": id, "origin": "manual", "direction": "out",
                            "account_id": SICREDI, "account_name": "Sicredi PJ",
                            "category_id": null, "category_name": "Energia",
                            "planting_id": null, "planting_name": null,
                            "amount": 85_000, "occurred_on": "2026-10-10",
                            "description": "Conta de energia", "version": 2,
                        })
                    };
                    Json(json!({ "data": data }))
                }),
            )
    })
    .await;
    (server, ledger, sent)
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

fn correct(id: &str, body: Value) -> Value {
    json!({ "operation_id": "finance_settlement_update", "path_params": { "id": id }, "body": body })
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
async fn a_batch_of_corrections_previews_each_settlement_the_count_and_the_balances() {
    let (server, ledger, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([
            correct(
                FIRST,
                json!({ "settled_on": "2026-11-10", "account_id": SICREDI })
            ),
            correct(SECOND, json!({ "amount": 350 })),
        ]),
    )
    .await;
    assert!(!error, "{answer}");
    // Banco A loses 300 and 200 and gets 350 back; Sicredi PJ gets 300.
    assert_eq!(
        answer["summary"],
        json!([
            "Empresa: Fazenda Boa",
            "Corrige 2 baixas · 1 com a data igual ao vencimento",
            "Banco A: o saldo cai R$ 1,50",
            "Sicredi PJ: o saldo sobe R$ 3,00",
        ])
    );
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Corrige a baixa da parcela 1 de Produtor (Energia)",
            "  Data do pagamento: 20/10/2026 → 10/11/2026",
            "  Conta: Banco A → Sicredi PJ",
            "  Falta na parcela depois: R$ 10,00",
            TITLE_LINE,
            DUE,
        ]
    );
    assert_eq!(
        lines(&answer["items"][1]),
        vec![
            "Empresa: Fazenda Boa",
            "Corrige a baixa da parcela 1 de Produtor (Energia)",
            "  Valor: R$ 2,00 → R$ 3,50",
            "  Falta na parcela depois: R$ 8,50",
            TITLE_LINE,
        ]
    );
    let items = &answer["apply"]["items"];
    assert_eq!(
        items[0]["body"]["version"], 3,
        "the title's version on its first item"
    );
    assert!(items[1]["body"].get("version").is_none(), "{items}");
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);
}

#[tokio::test]
async fn each_correction_is_applied_on_its_own_and_the_answer_says_which() {
    let (server, _, sent) = server().await;
    let (_, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "settled_on": "2026-10-03" })),
            correct(SECOND, json!({ "amount": 500 })),
        ]),
    )
    .await;
    let (error, applied) = call(&server, "apply_confirmed", answer["apply"].clone()).await;
    assert!(!error, "{applied}");
    assert_eq!(applied["items"][0]["status"], "done");
    assert_eq!(applied["items"][1]["status"], "failed");
    assert_eq!(
        applied["outcome"],
        json!([
            "Corrigidas: 1",
            "Não corrigidas: 1",
            format!("parcela 1 de Produtor (Energia): {EXCEEDS}"),
        ])
    );
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].1["version"], 3);
    assert!(sent[1].1.get("version").is_none());
    assert!(sent[0].2.starts_with("scc_test; item=0; batch="));
    assert!(sent[1].2.starts_with("scc_test; item=1; batch="));
}

#[tokio::test]
async fn a_correction_goes_with_settlements_only_and_at_most_100() {
    let (server, ledger, _) = server().await;
    let transfer = json!({
        "operation_id": "finance_transaction_update",
        "path_params": { "id": TRANSFER }, "body": { "amount": 1000, "version": 5 },
    });
    let (error, answer) = preview(
        &server,
        json!([correct(FIRST, json!({ "amount": 100 })), transfer]),
    )
    .await;
    assert!(error, "{answer}");
    let (error, answer) = preview(&server, json!([transfer, transfer])).await;
    assert!(error, "{answer}");
    assert!(answer.as_str().unwrap().contains("vão sozinhas"));
    let many: Vec<Value> = (0..101)
        .map(|_| correct(FIRST, json!({ "amount": 100 })))
        .collect();
    let (error, _) = preview(&server, Value::Array(many)).await;
    assert!(error);
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_register_names_the_payment_date_and_warns_on_the_due_date() {
    let (server, _, _) = server().await;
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
async fn a_register_names_the_card_it_is_paid_with() {
    let (server, _, _) = server().await;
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
    let (server, _, _) = server().await;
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
async fn a_payment_with_a_credit_card_names_it_and_its_installments() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_settlement_register",
            "body": {
                "title_id": TITLE, "installment_number": 1, "account_id": SICREDI,
                "amount": 100, "settled_on": "2026-11-09", "card_id": CREDIT_CARD,
                "installments": 3,
            },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert!(
        lines(&answer["items"][0]).contains(&"Cartão: Cartão de crédito · 3 parcelas".to_owned()),
        "{answer}"
    );
}

#[tokio::test]
async fn a_new_credit_card_shows_its_days_its_limit_and_what_it_already_owes() {
    let (server, ledger, _) = server().await;
    let card = |opening: Value| {
        json!([{
            "operation_id": "finance_card_register",
            "body": {
                "kind": "credit", "name": "Cartão Exemplo", "brand": "Bandeira Exemplo",
                "last_digits": "0000", "bank_account_id": SICREDI,
                "credit": {
                    "closing_day": 25, "due_day": 5, "controlled_from": "2026-01-01",
                    "limit": 500_000, "opening": opening,
                },
            },
        }])
    };
    let head = [
        "Empresa: Fazenda Boa",
        "Cartão de crédito: Cartão Exemplo · Conta que paga a fatura: Sicredi PJ",
        "Dia de fechamento: 25 · Dia de vencimento: 5 · Controlar a partir de: 01/01/2026",
        "Limite: R$ 5.000,00",
    ];
    for (opening, owed) in [
        (json!([]), vec![]),
        (
            json!([{ "month": "2026-01", "amount": 15_000 }]),
            vec!["Fatura que fecha em 01/2026: já devido R$ 150,00"],
        ),
        (
            json!([
                { "month": "2026-01", "amount": 15_000 },
                { "month": "2026-02", "amount": 5_000 },
            ]),
            vec![
                "Já devido nas faturas: R$ 200,00",
                "Fatura que fecha em 01/2026: já devido R$ 150,00",
                "Fatura que fecha em 02/2026: já devido R$ 50,00",
            ],
        ),
    ] {
        let (error, answer) = preview(&server, card(opening)).await;
        assert!(!error, "{answer}");
        assert_eq!(lines(&answer["items"][0]), [&head[..], &owed[..]].concat());
    }
    assert_eq!(ledger.lock().unwrap().previews.len(), 3);
}

#[tokio::test]
async fn an_account_sent_as_the_card_is_refused() {
    let (server, ledger, _) = server().await;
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
async fn a_correction_names_the_card_before_and_after() {
    let (server, _, _) = server().await;
    for (id, body, shown, before) in [
        (
            FIRST,
            json!({ "card_id": CARD }),
            Some("  Cartão: nenhum → Cartão da oficina"),
            Value::Null,
        ),
        (
            WITH_CARD,
            json!({ "card_id": OTHER_CARD }),
            Some("  Cartão: Cartão da oficina → Cartão do posto"),
            json!(CARD),
        ),
        (
            WITH_CARD,
            json!({ "card_id": null }),
            Some("  Cartão: Cartão da oficina → nenhum"),
            json!(CARD),
        ),
        (
            WITH_CARD,
            json!({ "account_id": SICREDI }),
            Some("  Cartão: Cartão da oficina → nenhum"),
            Value::Null,
        ),
        (
            WITH_CARD,
            json!({ "card_id": CARD, "amount": 250 }),
            None,
            json!(CARD),
        ),
        (WITH_CARD, json!({ "amount": 250 }), None, Value::Null),
        (
            WITH_CARD,
            json!({ "account_id": ACCOUNT.to_uppercase(), "card_id": CARD.to_uppercase() }),
            None,
            json!(CARD),
        ),
        (
            WITH_CARD,
            json!({ "account_id": ACCOUNT.to_uppercase(), "amount": 250 }),
            None,
            Value::Null,
        ),
    ] {
        let (error, answer) = preview(&server, json!([correct(id, body.clone())])).await;
        assert!(!error, "{answer}");
        let item = &answer["items"][0];
        let card: Vec<String> = lines(item)
            .into_iter()
            .filter(|line| line.starts_with("  Cartão:"))
            .collect();
        assert_eq!(card, shown.into_iter().collect::<Vec<_>>(), "{body}");
        assert_eq!(item["before"]["card_id"], before, "{body}");
    }
}

#[tokio::test]
async fn a_manual_transaction_correction_names_the_fields_and_the_accounts() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_transaction_update",
            "path_params": { "id": MANUAL },
            "body": { "amount": 58_000, "account_id": CAIXA, "category_id": CATEGORY, "version": 2 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Corrige a saída de R$ 850,00 de 10/10/2026 na conta Sicredi PJ (Conta de energia)",
            "Sicredi PJ: o saldo sobe R$ 850,00",
            "Caixa: o saldo cai R$ 580,00",
            "  Conta: Sicredi PJ → Caixa",
            "  Valor: R$ 850,00 → R$ 580,00",
            "  Categoria: Energia → Manutenção",
        ]
    );
    assert_eq!(answer["apply"]["items"][0]["body"]["version"], 2);
}

#[tokio::test]
async fn a_transfer_correction_shows_the_whole_transfer() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_transaction_update",
            "path_params": { "id": TRANSFER },
            "body": { "amount": 450_000, "to_account_id": ACCOUNT, "version": 5 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Corrige a transferência de R$ 5.000,00 de 10/10/2026, de Sicredi PJ para Caixa (Retirada)",
            "Sicredi PJ: o saldo sobe R$ 500,00",
            "Caixa: o saldo cai R$ 5.000,00",
            "Banco A: o saldo sobe R$ 4.500,00",
            "  Entra na conta: Caixa → Banco A",
            "  Valor: R$ 5.000,00 → R$ 4.500,00",
        ]
    );
    assert_eq!(answer["apply"]["items"][0]["body"]["version"], 5);
}

#[tokio::test]
async fn an_opening_balance_correction_says_every_balance_shifts() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_account_update",
            "path_params": { "id": SICREDI },
            "body": { "opening_balance": 39_500 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert!(
        lines(&answer["items"][0])
            .contains(&"O saldo da conta e de todos os lançamentos muda em −R$ 605,00.".to_owned()),
        "{answer}"
    );
}

#[tokio::test]
async fn the_corrections_are_sensitive_writes_with_the_payment_date_guidance() {
    let (server, _, _) = server().await;
    let classes = crate::operations::Operations::embedded().unwrap();
    for id in ["finance_settlement_update", "finance_transaction_update"] {
        assert_eq!(
            classes.get(id).map(|entry| entry.class),
            Some(crate::operations::Class::WriteS),
            "{id}"
        );
    }
    for id in ["finance_settlement_register", "finance_settlement_update"] {
        let (error, described) = call(
            &server,
            "describe_operation",
            json!({ "operation_id": id, "company_id": super::COMPANY }),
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
}

// --- QA [Backend]: version per title across interleaved titles, the model's own
// version never trusted, and a refused first item not stopping the rest (AC-30). ---

const OTHER_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000001e3";
const THIRD: &str = "0190a8a8-7b1c-7c3e-8f00-000000000073";

async fn two_titles() -> (super::Server, Sent) {
    let ledger = Shared::default();
    let sent = Sent::default();
    let shared = Arc::clone(&ledger);
    let patches = Arc::clone(&sent);
    let server = server_with(move |resource| {
        write_api(resource, shared)
            .route(
                "/accounts/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": account_name(&id) } }))
                }),
            )
            .route(
                "/settlements/{id}",
                get(|Path(id): Path<String>| async move {
                    let title = if id == SECOND { OTHER_TITLE } else { TITLE };
                    Json(json!({ "data": {
                        "id": id, "title_id": title, "installment_number": 1, "kind": "payment",
                        "account_id": ACCOUNT, "account_name": "Banco A",
                        "amount": 100, "interest": 0, "discount": 0, "net": 100,
                        "settled_on": "2026-10-20", "deleted_at": null,
                    } }))
                })
                .patch(
                    move |Path(id): Path<String>, Json(body): Json<Value>| {
                        let sent = Arc::clone(&patches);
                        async move {
                            sent.lock().unwrap().push((id.clone(), body.clone(), String::new()));
                            if body["settled_on"] == EXPIRED_DAY {
                                return (
                                    StatusCode::CONFLICT,
                                    Json(json!({ "error": { "code": "confirmation_expired", "message": EXPIRED } })),
                                )
                                    .into_response();
                            }
                            if body["amount"].as_i64().is_some_and(|amount| amount > 400) {
                                return (
                                    StatusCode::UNPROCESSABLE_ENTITY,
                                    Json(json!({ "error": { "code": "settlement_exceeds_installment", "message": EXCEEDS } })),
                                )
                                    .into_response();
                            }
                            Json(json!({ "data": { "id": id } })).into_response()
                        }
                    },
                ),
            )
    })
    .await;
    (server, sent)
}

#[tokio::test]
async fn qa_the_version_goes_on_the_first_item_of_each_title_and_the_models_is_ignored() {
    let (server, _) = two_titles().await;
    // FIRST and THIRD belong to TITLE, SECOND to OTHER_TITLE; the model sends stale
    // versions of its own on every item.
    let (error, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "settled_on": "2026-10-03", "version": 1 })),
            correct(SECOND, json!({ "settled_on": "2026-10-03", "version": 1 })),
            correct(THIRD, json!({ "settled_on": "2026-10-04", "version": 1 })),
        ]),
    )
    .await;
    assert!(!error, "{answer}");
    let items = &answer["apply"]["items"];
    assert_eq!(items[0]["body"]["version"], 3, "{items}");
    assert_eq!(items[1]["body"]["version"], 3, "{items}");
    assert!(items[2]["body"].get("version").is_none(), "{items}");
    assert_eq!(answer["summary"][1], "Corrige 3 baixas");
}

#[tokio::test]
// Updated by the CR delta (Prisma, direction (b)): a refused item stops the later
// items of its own title (THIRD) but not the other titles (SECOND).
async fn qa_a_refused_first_item_stops_only_its_own_title() {
    let (server, sent) = two_titles().await;
    let (_, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "amount": 500 })),
            correct(SECOND, json!({ "amount": 150 })),
            correct(THIRD, json!({ "amount": 120 })),
        ]),
    )
    .await;
    let (error, applied) = call(&server, "apply_confirmed", answer["apply"].clone()).await;
    assert!(!error, "{applied}");
    let statuses: Vec<&str> = applied["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["failed", "done", "pending"]);
    assert_eq!(
        applied["outcome"],
        json!([
            "Corrigidas: 1",
            "Não corrigidas: 2",
            format!("parcela 1 de Produtor (Energia): {EXCEEDS}"),
            "parcela 1 de Produtor (Energia): Parou: a correção anterior deste título não foi aplicada",
        ])
    );
    assert_eq!(sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn qa_a_correction_that_changes_nothing_shows_no_balance_line() {
    let (server, _) = two_titles().await;
    let (error, answer) = preview(
        &server,
        json!([correct(FIRST, json!({ "settled_on": "2026-10-03" }))]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(
        answer["summary"],
        json!([
            "Empresa: Fazenda Boa",
            "Corrige 1 baixa",
            "O saldo da conta não muda."
        ])
    );
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Corrige a baixa da parcela 1 de Produtor (Energia)",
            "  Data do pagamento: 20/10/2026 → 03/10/2026",
            "  Falta na parcela depois: R$ 10,00",
            TITLE_LINE,
        ]
    );
}

#[tokio::test]
async fn a_correction_that_moves_no_balance_says_so_once() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_transaction_update",
            "path_params": { "id": MANUAL },
            "body": { "occurred_on": "2026-10-12", "version": 2 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Corrige a saída de R$ 850,00 de 10/10/2026 na conta Sicredi PJ (Conta de energia)",
            "O saldo da conta não muda.",
            "  Data: 10/10/2026 → 12/10/2026",
        ]
    );
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_transaction_update",
            "path_params": { "id": TRANSFER },
            "body": { "description": "Retirada do sócio", "version": 5 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(
        lines(&answer["items"][0])[2..],
        [
            "Os saldos das contas não mudam.",
            "  Descrição: Retirada → Retirada do sócio",
        ]
    );
    let (error, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "settled_on": "2026-10-03" })),
            correct(SECOND, json!({ "settled_on": "2026-10-04" })),
        ]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(answer["summary"][2], "Os saldos das contas não mudam.");
}

#[tokio::test]
async fn the_talhao_and_free_texts_are_shown_clean() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_transaction_update",
            "path_params": { "id": BIDI },
            "body": { "planting_id": PLANTING, "version": 1 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert!(!answer.to_string().contains('\u{202e}'), "{answer}");
    assert_eq!(
        lines(&answer["items"][0]),
        vec![
            "Empresa: Fazenda Boa",
            "Corrige a entrada de R$ 100,00 de 10/10/2026 na conta Caixa (Venda de sobra)",
            "O saldo da conta não muda.",
            "  Talhão: nenhum → Talhão 3 (Safra 2026/27)",
        ]
    );
}

#[tokio::test]
async fn a_barter_offset_is_refused_in_the_preview() {
    let (server, ledger, sent) = server().await;
    let (error, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "settled_on": "2026-10-03" })),
            correct(OFFSET_ONE, json!({ "settled_on": "2026-10-03" })),
        ]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(answer["apply"], Value::Null);
    assert_eq!(answer["items"][1]["ready"], false);
    assert_eq!(answer["items"][1]["check"]["code"], "settlement_is_offset");
    assert_eq!(
        answer["items"][1]["check"]["message"],
        "Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la."
    );
    assert!(
        ledger.lock().unwrap().previews.is_empty(),
        "nothing registered"
    );
    assert!(sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_title_whose_first_correction_failed_stops_its_other_items() {
    for (day, status) in [("2026-01-01", "failed"), ("2026-01-02", "unconfirmed")] {
        let (server, _, sent) = server().await;
        let (_, answer) = preview(
            &server,
            json!([
                correct(FIRST, json!({ "settled_on": day })),
                correct(SECOND, json!({ "amount": 150 })),
            ]),
        )
        .await;
        let (error, applied) = call(&server, "apply_confirmed", answer["apply"].clone()).await;
        assert!(!error, "{applied}");
        assert_eq!(applied["items"][0]["status"], status, "{applied}");
        assert_eq!(applied["items"][1]["status"], "pending", "{applied}");
        assert_eq!(
            applied["items"][1]["message"],
            "Parou: a correção anterior deste título não foi aplicada"
        );
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1, "the second item is not sent");
        assert_eq!(sent[0].0, FIRST);
    }
}

#[tokio::test]
async fn an_expired_correction_expires_the_later_ones_of_its_title_without_a_call() {
    let (server, sent) = two_titles().await;
    let (_, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "settled_on": EXPIRED_DAY })),
            correct(SECOND, json!({ "amount": 150 })),
            correct(THIRD, json!({ "amount": 120 })),
        ]),
    )
    .await;

    let (error, applied) = call(&server, "apply_confirmed", answer["apply"].clone()).await;

    assert!(!error, "{applied}");
    assert_eq!(applied["items"][1]["status"], "done", "{applied}");
    for index in [0, 2] {
        assert_eq!(
            applied["items"][index],
            json!({
                "index": index, "status": "failed", "code": "confirmation_expired",
                "message": EXPIRED,
            })
        );
    }
    assert_eq!(sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn three_expired_corrections_of_one_title_answer_that_the_confirmation_expired() {
    let (server, _, sent) = server().await;
    let (_, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "settled_on": EXPIRED_DAY })),
            correct(SECOND, json!({ "amount": 150 })),
            correct(THIRD, json!({ "amount": 120 })),
        ]),
    )
    .await;

    let (error, applied) = call(&server, "apply_confirmed", answer["apply"].clone()).await;

    assert!(error, "{applied}");
    assert_eq!(applied, EXPIRED);
    assert_eq!(sent.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_same_settlement_twice_in_a_batch_is_refused() {
    let (server, ledger, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([
            correct(FIRST, json!({ "settled_on": "2026-10-03" })),
            correct(FIRST, json!({ "amount": 100 })),
        ]),
    )
    .await;
    assert!(error, "{answer}");
    assert_eq!(
        answer,
        "Item 1: Esta baixa aparece mais de uma vez no lote. Junte as mudanças dela num item só."
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_transfer_side_is_compared_by_account_id() {
    let (server, _, _) = server().await;
    let (error, answer) = preview(
        &server,
        json!([{
            "operation_id": "finance_transaction_update",
            "path_params": { "id": TRANSFER },
            "body": { "to_account_id": CAIXA.to_uppercase(), "from_account_id": SICREDI, "version": 5 },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(
        lines(&answer["items"][0])[2..],
        ["Os saldos das contas não mudam."]
    );
}

#[tokio::test]
async fn an_apply_of_a_correction_without_its_title_line_sends_nothing() {
    let (server, _, sent) = server().await;
    let (_, answer) = preview(
        &server,
        json!([correct(FIRST, json!({ "settled_on": "2026-10-03" }))]),
    )
    .await;
    let mut apply = answer["apply"].clone();
    let summary = apply["items"][0]["summary"].as_array_mut().unwrap();
    summary.retain(|line| {
        !line
            .as_str()
            .unwrap()
            .contains("Id da conta a pagar/receber")
    });
    let (error, text) = call(&server, "apply_confirmed", apply).await;
    assert!(error);
    assert_eq!(text, "O lote mudou depois da prévia. Gere uma nova prévia.");
    assert!(sent.lock().unwrap().is_empty());
}
