//! AC-10 of #157 (purchase-above-balance): the preview of
//! `finance_purchase_register` refuses a purchase above what the producer has,
//! with the API's message; the balance is the preview's company's.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{BOTH, COMPANY, COMPANY_B, FULL, server_with};

const PRODUCER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b0";
const PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b1";
const HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b2";
const EMPTY_HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b3";
const BROKEN_PRODUCT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b4";
const STRAY_HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b5";
const STORED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b6";
const CONTRACT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b7";
const FIXED_CONTRACT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000ba";
const DENIED_CONTRACT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000bb";
const API_MESSAGE: &str =
    "O produtor tem 50,00 sc (3.000 kg) nesta safra. A compra não pode passar disso.";
const WITHOUT_NOTE: &str = "Sem nota do produtor: o Funrural não será retido desta compra.";
const NOTE_UNANSWERED: &str = "Nota do produtor não informada: se a empresa retém imposto, a compra só é lançada com a resposta. O produtor tem nota, emitida ou a emitir?";
const TAXES_KEPT: &str = "Os impostos desta compra não mudam.";
const NOTE_MISSING: &str = "Nota do produtor não informada.";
const DUE_UNREAD: &str = "Não consegui ver o vencimento; confira na conta depois de gravar.";
const NOTE_BACK: &str = "Nota do produtor passa a \"com nota\": os impostos dele voltam a valer; se houver imposto retido, o valor a pagar diminui.";

const fn sc(sacks: i64) -> i64 {
    sacks * 60_000
}

/// The fake API's balances per company (the API answers by `X-Company-Id`),
/// the stock reads it saw (company header, query) and the purchases posted.
#[derive(Default)]
struct Ledger {
    balances: HashMap<String, i64>,
    reads: Vec<(Option<String>, HashMap<String, String>)>,
    posted: Vec<Value>,
}

type State = Arc<Mutex<Ledger>>;

fn company(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-company-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

async fn server() -> (super::Server, State) {
    let state = State::default();
    {
        let mut ledger = state.lock().unwrap();
        ledger.balances.insert(COMPANY.to_owned(), sc(100));
        ledger.balances.insert(COMPANY_B.to_owned(), sc(10));
    }
    let reads = state.clone();
    let writes = state.clone();
    let server = server_with(move |resource| {
        write_api(resource, Shared::default())
            .route(
                "/stock-balances",
                get(
                    move |headers: HeaderMap, Query(query): Query<HashMap<String, String>>| {
                        let state = reads.clone();
                        async move {
                            let company = company(&headers);
                            let mut ledger = state.lock().unwrap();
                            ledger.reads.push((company.clone(), query.clone()));
                            if query.get("product_id").map(String::as_str) == Some(BROKEN_PRODUCT) {
                                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                            }
                            let harvest = query.get("harvest_id").cloned();
                            if harvest.as_deref() == Some(EMPTY_HARVEST) {
                                return Json(json!({ "data": [], "meta": { "page": 1, "per_page": 20, "total": 0 } }))
                                    .into_response();
                            }
                            let company = company.unwrap_or_default();
                            // A stray row of another company, which the MCP must not count.
                            let owner = if harvest.as_deref() == Some(STRAY_HARVEST) {
                                COMPANY_B.to_owned()
                            } else {
                                company.clone()
                            };
                            let quantity = ledger.balances.get(&company).copied().unwrap_or_default();
                            Json(json!({ "data": [{
                                "company_id": owner, "product_id": PRODUCT, "product_name": "Soja",
                                "category": "grain", "subcategory": "soybean", "unit": "kg",
                                "owner_id": PRODUCER, "owner_name": "João Silva",
                                "harvest_id": harvest,
                                "harvest_name": harvest.as_ref().map(|_| "2025/26"),
                                "quantity": quantity, "value": 0, "average_cost": null,
                                "negative": quantity < 0,
                            }], "meta": { "page": 1, "per_page": 20, "total": 1 } }))
                            .into_response()
                        }
                    },
                ),
            )
            .route(
                "/contracts/{id}",
                get(|Path(id): Path<String>| async move {
                    if id == DENIED_CONTRACT {
                        return StatusCode::FORBIDDEN.into_response();
                    }
                    let (pricing, price) = if id == FIXED_CONTRACT {
                        ("fixed", json!(12_000))
                    } else {
                        ("to_be_fixed", Value::Null)
                    };
                    Json(json!({ "data": {
                        "id": id, "kind": "purchase", "pricing": pricing, "price_per_sack": price,
                    } }))
                    .into_response()
                }),
            )
            .route(
                "/purchases",
                axum::routing::post(move |headers: HeaderMap, Json(body): Json<Value>| {
                    let state = writes.clone();
                    async move {
                        let company = company(&headers).unwrap_or_default();
                        let mut ledger = state.lock().unwrap();
                        ledger.posted.push(body.clone());
                        let quantity = body["quantity"].as_i64().unwrap_or_default();
                        let balance = ledger.balances.get(&company).copied().unwrap_or_default();
                        let after = balance - quantity;
                        if after < 0 {
                            return (
                                StatusCode::UNPROCESSABLE_ENTITY,
                                Json(json!({ "error": {
                                    "code": "purchase_above_balance", "message": API_MESSAGE,
                                    "field": "quantity",
                                } })),
                            )
                                .into_response();
                        }
                        ledger.balances.insert(company, after);
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "data": { "id": STORED, "quantity": quantity, "status": "pending" },
                                "negative_balances": [],
                            })),
                        )
                            .into_response()
                    }
                }),
            )
            .route(
                "/purchases/{id}",
                get(|Path(id): Path<String>| async move {
                    let note = (id == CONTRACT).then_some("without_note");
                    Json(json!({ "data": {
                        "producer_note": note,
                        "id": id, "producer_id": PRODUCER, "product_id": PRODUCT,
                        "quantity": sc(30), "contract_id": null, "status": "priced", "version": 1,
                    } }))
                }),
            )
            .route(
                "/invoices/{id}",
                get(|Path(id): Path<String>| async move {
                    if id != STORED {
                        return (
                            StatusCode::NOT_FOUND,
                            Json(json!({ "error": {
                                "code": "not_found", "message": "Registro não encontrado.",
                            } })),
                        )
                            .into_response();
                    }
                    Json(json!({ "data": {
                        "id": id, "number": "4821", "issuer_name": "João da Silva",
                        "total": 3_000_000,
                    } }))
                    .into_response()
                }),
            )
    })
    .await;
    (server, state)
}

fn register(quantity: i64, harvest: Option<&str>) -> Value {
    register_with(quantity, harvest, PRODUCT, json!({}))
}

fn register_with(quantity: i64, harvest: Option<&str>, product: &str, extra: Value) -> Value {
    let mut body = json!({
        "producer_id": PRODUCER, "product_id": product,
        "quantity": quantity, "purchased_on": "2026-11-16",
    });
    if let Some(harvest) = harvest {
        body["harvest_id"] = json!(harvest);
    }
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }
    json!({ "operation_id": "finance_purchase_register", "body": body })
}

async fn preview_as(server: &super::Server, token: &str, company: &str, items: Value) -> Value {
    let (is_error, text) = server
        .call_as(
            token,
            "preview_write",
            json!({ "company_id": company, "items": items }),
        )
        .await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

async fn preview(server: &super::Server, items: Value) -> Value {
    preview_as(server, FULL, COMPANY, items).await
}

async fn apply_as(server: &super::Server, token: &str, shown: &Value) -> Value {
    let (is_error, text) = server
        .call_as(token, "apply_confirmed", shown["apply"].clone())
        .await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

/// The line of a balance that couldn't be read (at most one).
fn balance_line(shown: &Value, index: usize) -> Option<String> {
    let lines: Vec<String> = shown["items"][index]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| line.contains("saldo"))
        .map(str::to_owned)
        .collect();
    assert!(lines.len() <= 1, "{shown}");
    lines.into_iter().next()
}

fn ready(shown: &Value, index: usize) -> bool {
    shown["items"][index].get("check").is_none()
}

/// The message of an item refused for passing what the producer has; nothing can be applied.
fn refused(shown: &Value, index: usize) -> String {
    let item = &shown["items"][index];
    assert_eq!(item["ready"], false, "{shown}");
    assert_eq!(item["check"]["code"], "purchase_above_balance", "{shown}");
    assert_eq!(item["check"]["hint"], Value::Null, "{shown}");
    assert_eq!(shown["apply"], Value::Null, "{shown}");
    item["check"]["message"].as_str().unwrap().to_owned()
}

fn only(amount: &str) -> String {
    format!("O produtor tem {amount}. A compra não pode passar disso.")
}

#[tokio::test]
async fn a_purchase_above_the_balance_is_not_ready_and_offers_no_confirmation() {
    let (server, state) = server().await;
    let fixation = json!({ "contract": { "contract_id": CONTRACT } });

    for item in [
        register(sc(130), Some(HARVEST)),
        register_with(sc(101), Some(HARVEST), PRODUCT, fixation),
    ] {
        let shown = preview(&server, json!([item])).await;
        assert_eq!(
            refused(&shown, 0),
            only("100,00 sc (6.000 kg) nesta safra"),
            "{shown}"
        );
        assert_eq!(
            shown["items"][0]["lines"],
            json!(["Empresa: Fazenda Boa"]),
            "{shown}"
        );
    }
    assert!(state.lock().unwrap().posted.is_empty());
}

#[tokio::test]
async fn a_balance_below_zero_or_with_no_row_sells_nothing() {
    let (server, state) = server().await;
    state
        .lock()
        .unwrap()
        .balances
        .insert(COMPANY.to_owned(), -sc(5));

    for (harvest, has) in [
        (Some(HARVEST), "0,00 sc (0 kg) nesta safra"),
        (Some(EMPTY_HARVEST), "0,00 sc (0 kg) nesta safra"),
        (None, "0,00 sc (0 kg) sem safra"),
    ] {
        let shown = preview(&server, json!([register(sc(2), harvest)])).await;
        assert_eq!(refused(&shown, 0), only(has), "{shown}");
    }
    let reads = &state.lock().unwrap().reads;
    let without = &reads.last().unwrap().1;
    assert_eq!(
        without.get("without_harvest").map(String::as_str),
        Some("true")
    );
    assert!(!without.contains_key("harvest_id"));
    assert_eq!(without.get("owner_id").map(String::as_str), Some(PRODUCER));
    assert_eq!(
        without.get("include_zero").map(String::as_str),
        Some("true")
    );
}

#[tokio::test]
async fn a_purchase_of_the_whole_balance_is_applied_and_carries_no_confirmation() {
    let (server, state) = server().await;

    let shown = preview(&server, json!([register(sc(100), Some(HARVEST))])).await;
    assert!(ready(&shown, 0), "{shown}");
    assert_eq!(balance_line(&shown, 0), None);

    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    let ledger = state.lock().unwrap();
    assert_eq!(ledger.balances[COMPANY], 0);
    assert!(ledger.posted[0].get("confirm_negative_balance").is_none());
}

#[tokio::test]
async fn a_balance_that_fell_after_the_preview_answers_the_apis_refusal() {
    let (server, state) = server().await;

    let shown = preview(&server, json!([register(sc(80), Some(HARVEST))])).await;
    assert!(ready(&shown, 0), "{shown}");
    state
        .lock()
        .unwrap()
        .balances
        .insert(COMPANY.to_owned(), sc(50));

    let answer = apply_as(&server, FULL, &shown).await;
    let item = &answer["items"][0];
    assert_eq!(item["status"], "failed", "{answer}");
    assert_eq!(item["code"], "purchase_above_balance");
    assert_eq!(item["message"], API_MESSAGE);
    assert_eq!(state.lock().unwrap().balances[COMPANY], sc(50));
}

#[tokio::test]
async fn an_unreadable_balance_says_so_and_leaves_the_answer_to_the_api() {
    let (server, _) = server().await;

    let item = register_with(sc(1_000), Some(HARVEST), BROKEN_PRODUCT, json!({}));
    let shown = preview(&server, json!([item])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(
            "Não foi possível conferir o saldo de X agora. Se a compra passar do que ele tem, ela não será lançada."
        )
    );
    assert!(ready(&shown, 0), "{shown}");

    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "failed", "{answer}");
    assert_eq!(answer["items"][0]["code"], "purchase_above_balance");
}

// The balance read is the preview company's; another company's row never counts.
#[tokio::test]
async fn the_balance_is_the_preview_company_s_only() {
    let (server, state) = server().await;

    let shown = preview_as(
        &server,
        BOTH,
        COMPANY_B,
        json!([register(sc(20), Some(HARVEST))]),
    )
    .await;
    assert_eq!(
        refused(&shown, 0),
        only("10,00 sc (600 kg) nesta safra"),
        "{shown}"
    );
    {
        let ledger = state.lock().unwrap();
        assert!(!ledger.reads.is_empty());
        assert!(
            ledger
                .reads
                .iter()
                .all(|(company, _)| company.as_deref() == Some(COMPANY_B)),
            "{:?}",
            ledger.reads
        );
    }

    // COMPANY has 100 sc.
    let shown = preview_as(
        &server,
        BOTH,
        COMPANY,
        json!([register(sc(20), Some(HARVEST))]),
    )
    .await;
    assert!(ready(&shown, 0), "{shown}");

    // An answer naming another company's balance is not read as this one's.
    let shown = preview(&server, json!([register(sc(500), Some(STRAY_HARVEST))])).await;
    assert!(
        balance_line(&shown, 0)
            .unwrap()
            .starts_with("Não foi possível conferir o saldo"),
        "{shown}"
    );
}

#[tokio::test]
async fn a_purchase_update_reads_no_balance() {
    let (server, state) = server().await;

    let update = json!({
        "operation_id": "finance_purchase_update",
        "path_params": { "id": STORED },
        "body": { "withholding_tax_ids": [] },
    });
    let shown = preview(&server, json!([update])).await;
    assert_eq!(balance_line(&shown, 0), None);
    assert!(state.lock().unwrap().reads.is_empty());
}

// Items of one batch on the same balance count in sequence, but one refused takes nothing.
#[tokio::test]
async fn purchases_of_one_batch_count_in_sequence() {
    let (server, state) = server().await;

    let shown = preview(
        &server,
        json!([
            register(sc(60), Some(HARVEST)),
            register(sc(60), Some(HARVEST)),
            register(sc(40), Some(HARVEST))
        ]),
    )
    .await;
    assert!(ready(&shown, 0), "{shown}");
    assert_eq!(
        refused(&shown, 1),
        only("40,00 sc (2.400 kg) nesta safra"),
        "{shown}"
    );
    assert!(ready(&shown, 2), "{shown}");
    assert!(state.lock().unwrap().posted.is_empty());
}

// #96 AC-12: the moment in Brasília, or that there is none; a named entry or a fixed
// contract gives the price itself.
#[tokio::test]
async fn a_purchases_preview_says_its_moment_or_that_it_has_none() {
    let (server, state) = server().await;
    let agreed = "Compra feita em 10/03/2026 às 11:00";
    let unknown = "Sem hora: vale a última lousa lançada.";

    for (extra, expected) in [
        (
            json!({ "purchased_at": "2026-03-10T11:00:00-03:00" }),
            vec![agreed],
        ),
        (
            json!({ "purchased_at": "2026-03-10T14:00:59Z", "contract": { "contract_id": CONTRACT } }),
            vec![agreed],
        ),
        (
            json!({ "purchased_at": "2026-03-11T02:30:00Z", "spot_price": { "board_price_id": STORED } }),
            vec!["Compra feita em 10/03/2026 às 23:30"],
        ),
        (json!({}), vec![unknown]),
        (
            json!({ "purchased_at": null, "spot_price": { "board_price_id": null } }),
            vec![unknown],
        ),
        (
            json!({ "spot_price": { "board_price_id": STORED } }),
            vec![],
        ),
        (
            json!({ "contract": { "contract_id": CONTRACT, "board_price_id": STORED } }),
            vec![],
        ),
        (
            json!({ "contract": { "contract_id": CONTRACT } }),
            vec![unknown],
        ),
        (
            json!({ "contract": { "contract_id": FIXED_CONTRACT } }),
            vec![],
        ),
        (
            json!({ "purchased_at": "2026-03-10T11:00:00-03:00", "contract": { "contract_id": FIXED_CONTRACT } }),
            vec![agreed],
        ),
        (
            json!({ "contract": { "contract_id": DENIED_CONTRACT } }),
            vec![],
        ),
    ] {
        let item = register_with(sc(10), Some(HARVEST), PRODUCT, extra.clone());
        let shown = preview(&server, json!([item])).await;
        let due = if extra["spot_price"].is_null() {
            vec![]
        } else {
            vec![DUE_UNREAD]
        };
        let expected = [
            vec!["Empresa: Fazenda Boa"],
            expected,
            vec![NOTE_UNANSWERED],
            due,
        ]
        .concat();
        assert_eq!(shown["items"][0]["lines"], json!(expected), "{extra}");
        assert_eq!(
            shown["apply"]["items"][0]["body"]["purchased_at"],
            extra["purchased_at"]
        );
    }

    let item = register_with(
        sc(100),
        Some(HARVEST),
        PRODUCT,
        json!({ "purchased_at": "2026-03-10T11:00:00-03:00" }),
    );
    let shown = preview(&server, json!([item])).await;
    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    assert_eq!(
        state.lock().unwrap().posted[0]["purchased_at"],
        "2026-03-10T11:00:00-03:00"
    );
}

#[tokio::test]
async fn a_purchases_preview_names_the_note_it_ties_and_there_is_none_without_reading_it() {
    let (server, state) = server().await;
    let opened_from = |note: &str| {
        let note = json!({ "fiscal_invoice_id": note });
        json!([register_with(sc(10), Some(HARVEST), PRODUCT, note)])
    };

    let shown = preview(&server, opened_from(STORED)).await;
    let (is_error, unread) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": opened_from(CONTRACT) }),
        )
        .await;

    assert_eq!(
        shown["items"][0]["lines"],
        json!([
            "Empresa: Fazenda Boa",
            "Sem hora: vale a última lousa lançada.",
            "Compra aberta a partir da nota 4821, de João da Silva, R$ 30.000,00: a nota fica ligada a ela.",
        ])
    );
    assert!(is_error, "{unread}");
    assert!(
        unread.contains("Não consegui ler a nota desta compra. Registro não encontrado."),
        "{unread}"
    );
    assert!(state.lock().unwrap().posted.is_empty());
}

#[tokio::test]
async fn a_purchases_preview_says_when_funrural_is_not_withheld_or_the_note_is_unanswered() {
    let (server, _) = server().await;
    let note_lines = |shown: &Value| -> Vec<String> {
        shown["items"][0]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .filter(|line| {
                line.contains("ota do produtor") || line.contains("impostos desta compra")
            })
            .map(str::to_owned)
            .collect()
    };
    let update = |id: &str, body: Value| json!({ "operation_id": "finance_purchase_update", "path_params": { "id": id }, "body": body });
    let register = |note: &str| {
        register_with(
            sc(10),
            Some(HARVEST),
            PRODUCT,
            json!({ "producer_note": note }),
        )
    };

    for (item, expected) in [
        (register("without_note"), vec![WITHOUT_NOTE]),
        (register("with_note"), vec![]),
        (register("note_to_come"), vec![]),
        (
            register_with(
                sc(10),
                Some(HARVEST),
                PRODUCT,
                json!({ "fiscal_invoice_id": STORED }),
            ),
            vec![],
        ),
        (
            register_with(
                sc(10),
                Some(HARVEST),
                PRODUCT,
                json!({ "withholding_tax_ids": [] }),
            ),
            vec![NOTE_UNANSWERED],
        ),
        (
            update(STORED, json!({ "producer_note": "without_note" })),
            vec![WITHOUT_NOTE],
        ),
        (
            update(STORED, json!({ "withholding_tax_ids": [] })),
            vec![NOTE_MISSING],
        ),
        (
            update(
                STORED,
                json!({ "spot_price": { "board_price_id": STORED } }),
            ),
            vec![TAXES_KEPT],
        ),
        (
            update(CONTRACT, json!({ "withholding_tax_ids": [] })),
            vec![WITHOUT_NOTE],
        ),
        (
            update(CONTRACT, json!({ "producer_note": "with_note" })),
            vec![NOTE_BACK],
        ),
        (
            update(CONTRACT, json!({ "producer_note": "note_to_come" })),
            vec![NOTE_BACK],
        ),
        (
            update(
                CONTRACT,
                json!({ "producer_note": "with_note", "withholding_tax_ids": [] }),
            ),
            vec![],
        ),
    ] {
        let shown = preview(&server, json!([item])).await;
        assert_eq!(note_lines(&shown), expected, "{item}");
    }
}
