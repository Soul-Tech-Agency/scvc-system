//! AC-3b (H4b, negative-producer-balance): the preview of
//! `finance_purchase_register` shows the negative-balance line when the
//! purchase takes the producer below zero, and only then does the write carry
//! `confirm_negative_balance`; the balance is the preview's company's.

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
/// Its balance row carries no names (null), as F1 of the H4b QA.
const NAMELESS_HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b8";
/// Its balance row carries no names and the harvest record has none either.
const UNNAMED_HARVEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b9";
const API_MESSAGE: &str =
    "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const WITHOUT_NOTE: &str = "Sem nota do produtor: o Funrural não será retido desta compra.";
const NOTE_UNANSWERED: &str = "Nota do produtor não informada: se a empresa retém imposto, a compra só é lançada com a resposta. O produtor tem nota, emitida ou a emitir?";
const TAXES_KEPT: &str = "Os impostos desta compra não mudam.";
const NOTE_MISSING: &str = "Nota do produtor não informada.";
const NOTE_BACK: &str = "Nota do produtor passa a \"com nota\": os impostos dele voltam a valer; se houver imposto retido, o valor a pagar diminui.";
const NEW_PREVIEW: &str = "A compra deixaria o saldo do produtor negativo, e a prévia não mostrou isso. Gere uma nova prévia; se o saldo não puder ser conferido, lance a compra pela tela.";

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
    /// Every path the fake API was asked for, in order.
    paths: Vec<String>,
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
    let seen = state.clone();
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
                            let named = !matches!(
                                harvest.as_deref(),
                                Some(NAMELESS_HARVEST | UNNAMED_HARVEST)
                            );
                            let name = |name: &str| named.then(|| name.to_owned());
                            Json(json!({ "data": [{
                                "company_id": owner, "product_id": PRODUCT, "product_name": name("Soja"),
                                "category": "grain", "subcategory": "soybean", "unit": "kg",
                                "owner_id": PRODUCER, "owner_name": name("João Silva"),
                                "harvest_id": harvest,
                                "harvest_name": harvest.as_ref().and_then(|_| name("2025/26")),
                                "quantity": quantity, "value": 0, "average_cost": null,
                                "negative": quantity < 0,
                            }], "meta": { "page": 1, "per_page": 20, "total": 1 } }))
                            .into_response()
                        }
                    },
                ),
            )
            .route(
                "/products/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": "Milho" } }))
                }),
            )
            .route(
                "/harvests/{id}",
                get(|Path(id): Path<String>| async move {
                    let name = (id != UNNAMED_HARVEST).then_some("2024/25");
                    Json(json!({ "data": { "id": id, "name": name } }))
                }),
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
                        if after < 0 && body["confirm_negative_balance"] != true {
                            return (
                                StatusCode::UNPROCESSABLE_ENTITY,
                                Json(json!({ "error": {
                                    "code": "negative_balance_unconfirmed", "message": API_MESSAGE,
                                } })),
                            )
                                .into_response();
                        }
                        ledger.balances.insert(company, after);
                        let negative: Vec<Value> = if after < 0 {
                            vec![json!({ "product_id": PRODUCT, "owner_id": PRODUCER, "quantity": after })]
                        } else {
                            vec![]
                        };
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "data": { "id": STORED, "quantity": quantity, "status": "pending" },
                                "negative_balances": negative,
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
            .layer(axum::middleware::from_fn(
                move |request: axum::extract::Request, next: axum::middleware::Next| {
                    let seen = seen.clone();
                    async move {
                        seen.lock().unwrap().paths.push(request.uri().path().to_owned());
                        next.run(request).await
                    }
                },
            ))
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

/// The item's balance line: the negative one or the fallback (at most one).
fn balance_line(shown: &Value, index: usize) -> Option<String> {
    let lines: Vec<String> = shown["items"][index]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| line.contains("saldo") || line.contains("Saldo"))
        .map(str::to_owned)
        .collect();
    assert!(lines.len() <= 1, "{shown}");
    lines.into_iter().next()
}

fn flagged(shown: &Value, index: usize) -> bool {
    let body = &shown["apply"]["items"][index]["body"];
    match body.get("confirm_negative_balance") {
        None => false,
        Some(Value::Bool(true)) => true,
        other => panic!("unexpected flag {other:?} in {shown}"),
    }
}

fn line(falta: &str, saldo: &str) -> String {
    format!(
        "Saldo negativo: esta compra deixa o saldo de João Silva em Soja, safra 2025/26, negativo em {falta} sc (hoje: {saldo} sc). Ao confirmar, a compra é lançada mesmo assim."
    )
}

// AC-3b 1 and 2: the line, then the confirmed write carries the flag and is recorded in full.
#[tokio::test]
async fn a_purchase_below_zero_shows_the_line_and_its_write_is_confirmed() {
    let (server, state) = server().await;

    let shown = preview(&server, json!([register(sc(130), Some(HARVEST))])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(line("30,00", "100,00").as_str())
    );
    assert_ne!(shown["items"][0]["ready"], false, "{shown}");
    assert!(flagged(&shown, 0));

    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    let ledger = state.lock().unwrap();
    assert_eq!(ledger.posted.len(), 1);
    assert_eq!(ledger.posted[0]["confirm_negative_balance"], true);
    assert_eq!(ledger.posted[0]["quantity"], sc(130));
    assert_eq!(ledger.balances[COMPANY], -sc(30));
}

// AC-3b 1: a contract fixation of a purchase contract is the same write.
#[tokio::test]
async fn a_purchase_contract_fixation_shows_the_line_too() {
    let (server, _) = server().await;

    let fixation = register_with(
        sc(101),
        Some(HARVEST),
        PRODUCT,
        json!({ "contract": { "contract_id": CONTRACT } }),
    );
    let shown = preview(&server, json!([fixation])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(line("1,00", "100,00").as_str())
    );
    assert!(flagged(&shown, 0));
}

// AC-3b 1: a balance already negative is shown with its minus sign; a balance with no row is zero.
#[tokio::test]
async fn the_balance_before_keeps_its_sign_and_no_row_reads_as_zero() {
    let (server, state) = server().await;
    state
        .lock()
        .unwrap()
        .balances
        .insert(COMPANY.to_owned(), -sc(5));

    let shown = preview(&server, json!([register(sc(10), Some(HARVEST))])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(line("15,00", "-5,00").as_str())
    );

    let shown = preview(&server, json!([register(sc(2), Some(EMPTY_HARVEST))])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(
            "Saldo negativo: esta compra deixa o saldo de X em Milho, safra 2024/25, negativo em 2,00 sc (hoje: 0,00 sc). Ao confirmar, a compra é lançada mesmo assim."
        )
    );
    assert!(flagged(&shown, 0));

    let shown = preview(&server, json!([register(sc(10), None)])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(
            "Saldo negativo: esta compra deixa o saldo de João Silva em Soja, sem safra, negativo em 15,00 sc (hoje: -5,00 sc). Ao confirmar, a compra é lançada mesmo assim."
        )
    );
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

// AC-3b 3: no negative, no line, no flag; a flag the model put in the body is dropped.
#[tokio::test]
async fn a_purchase_the_balance_covers_has_no_line_and_no_flag() {
    let (server, state) = server().await;

    for item in [
        register(sc(100), Some(HARVEST)),
        register_with(
            sc(40),
            Some(HARVEST),
            PRODUCT,
            json!({ "confirm_negative_balance": true }),
        ),
    ] {
        let shown = preview(&server, json!([item])).await;
        assert_eq!(balance_line(&shown, 0), None, "{shown}");
        assert!(!flagged(&shown, 0));
        assert!(
            shown["items"][0]["after"]
                .get("confirm_negative_balance")
                .is_none()
        );
    }
    let shown = preview(&server, json!([register(sc(60), Some(HARVEST))])).await;
    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    assert!(
        state.lock().unwrap().posted[0]
            .get("confirm_negative_balance")
            .is_none()
    );
}

// AC-3b 4: the balance changed after a preview without the line: nothing written, the API's
// message, a new preview asked; the flag was never added.
#[tokio::test]
async fn a_balance_that_fell_after_the_preview_fails_the_item_and_asks_a_new_preview() {
    let (server, state) = server().await;

    let shown = preview(&server, json!([register(sc(80), Some(HARVEST))])).await;
    assert_eq!(balance_line(&shown, 0), None);
    state
        .lock()
        .unwrap()
        .balances
        .insert(COMPANY.to_owned(), sc(50));

    let answer = apply_as(&server, FULL, &shown).await;
    let item = &answer["items"][0];
    assert_eq!(item["status"], "failed", "{answer}");
    assert_eq!(item["code"], "negative_balance_unconfirmed");
    assert_eq!(item["message"], API_MESSAGE);
    assert_eq!(item["hint"], NEW_PREVIEW);
    let ledger = state.lock().unwrap();
    assert_eq!(ledger.balances[COMPANY], sc(50));
    assert!(ledger.posted[0].get("confirm_negative_balance").is_none());
}

// AC-3b 5: the balance cannot be read: the fallback line and never the flag.
#[tokio::test]
async fn an_unreadable_balance_shows_the_fallback_and_never_confirms() {
    let (server, state) = server().await;

    let item = register_with(
        sc(1_000),
        Some(HARVEST),
        BROKEN_PRODUCT,
        json!({ "confirm_negative_balance": true }),
    );
    let shown = preview(&server, json!([item])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(
            "Não foi possível conferir o saldo de X agora. Se a compra deixar o saldo negativo, ela não será lançada."
        )
    );
    assert_ne!(shown["items"][0]["ready"], false, "{shown}");
    assert!(!flagged(&shown, 0));

    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "failed", "{answer}");
    assert_eq!(answer["items"][0]["hint"], NEW_PREVIEW, "{answer}");
    assert!(
        state.lock().unwrap().posted[0]
            .get("confirm_negative_balance")
            .is_none()
    );
}

// F1 (H4b QA): a balance row without names never prints a placeholder; the
// names come from the records, and a name still unreadable gives the fallback
// line with no flag (AC-3b has no name fallback for the negative line).
#[tokio::test]
async fn a_row_without_names_takes_them_from_the_records_or_falls_back() {
    let (server, state) = server().await;

    let shown = preview(&server, json!([register(sc(102), Some(NAMELESS_HARVEST))])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(
            "Saldo negativo: esta compra deixa o saldo de X em Milho, safra 2024/25, negativo em 2,00 sc (hoje: 100,00 sc). Ao confirmar, a compra é lançada mesmo assim."
        ),
        "{shown}"
    );
    assert!(flagged(&shown, 0));

    let shown = preview(&server, json!([register(sc(102), Some(UNNAMED_HARVEST))])).await;
    assert_eq!(
        balance_line(&shown, 0).as_deref(),
        Some(
            "Não foi possível conferir o saldo de X agora. Se a compra deixar o saldo negativo, ela não será lançada."
        ),
        "{shown}"
    );
    assert!(!flagged(&shown, 0));
    assert_ne!(shown["items"][0]["ready"], false, "{shown}");
    let without_note_question = shown.to_string().replace("emitida ou a emitir?", "");
    assert!(!without_note_question.contains('?'), "{shown}");
    assert!(
        state
            .lock()
            .unwrap()
            .reads
            .iter()
            .all(|(company, _)| company.as_deref() == Some(COMPANY))
    );
}

// L-3 (H4b Code Review): names are read only for the negative line; a purchase
// the balance covers, on a nameless row whose record has no name either,
// shows no line, reads no name and carries no flag.
#[tokio::test]
async fn a_covered_purchase_on_a_nameless_row_reads_no_name_and_shows_no_line() {
    let (server, state) = server().await;

    let shown = preview(&server, json!([register(sc(40), Some(UNNAMED_HARVEST))])).await;
    assert_eq!(balance_line(&shown, 0), None, "{shown}");
    assert!(!flagged(&shown, 0));
    assert_ne!(shown["items"][0]["ready"], false, "{shown}");
    let ledger = state.lock().unwrap();
    assert!(
        ledger.paths.iter().any(|path| path == "/stock-balances"),
        "{:?}",
        ledger.paths
    );
    assert!(
        !ledger.paths.iter().any(|path| {
            ["/partners/", "/products/", "/harvests/"]
                .iter()
                .any(|prefix| path.starts_with(prefix))
        }),
        "{:?}",
        ledger.paths
    );
}

// AC-3b 6: the balance read is the preview company's; another company's row never counts.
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
        balance_line(&shown, 0).as_deref(),
        Some(line("10,00", "10,00").as_str())
    );
    assert!(flagged(&shown, 0));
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
    let answer = apply_as(&server, BOTH, &shown).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    {
        let ledger = state.lock().unwrap();
        assert_eq!(ledger.balances[COMPANY], sc(100));
        assert_eq!(ledger.balances[COMPANY_B], -sc(10));
    }

    // COMPANY holds 100 sc, so 20 sc there is no negative.
    let shown = preview_as(
        &server,
        BOTH,
        COMPANY,
        json!([register(sc(20), Some(HARVEST))]),
    )
    .await;
    assert_eq!(balance_line(&shown, 0), None);

    // An answer naming another company's balance is not read as this one's.
    let shown = preview(&server, json!([register(sc(500), Some(STRAY_HARVEST))])).await;
    assert!(
        balance_line(&shown, 0)
            .unwrap()
            .starts_with("Não foi possível conferir o saldo"),
        "{shown}"
    );
    assert!(!flagged(&shown, 0));
}

// AC-3b 6: other assistant writes are unchanged: a purchase update reads no balance.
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

// Items of one batch on the same balance count in sequence.
#[tokio::test]
async fn purchases_of_one_batch_count_in_sequence() {
    let (server, state) = server().await;

    let shown = preview(
        &server,
        json!([
            register(sc(60), Some(HARVEST)),
            register(sc(60), Some(HARVEST))
        ]),
    )
    .await;
    assert_eq!(balance_line(&shown, 0), None);
    assert!(!flagged(&shown, 0));
    assert_eq!(
        balance_line(&shown, 1).as_deref(),
        Some(line("20,00", "40,00").as_str())
    );
    assert!(flagged(&shown, 1));

    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    assert_eq!(answer["items"][1]["status"], "done", "{answer}");
    assert_eq!(state.lock().unwrap().balances[COMPANY], -sc(20));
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
        let expected = [
            vec!["Empresa: Fazenda Boa"],
            expected,
            vec![NOTE_UNANSWERED],
        ]
        .concat();
        assert_eq!(shown["items"][0]["lines"], json!(expected), "{extra}");
        assert_eq!(
            shown["apply"]["items"][0]["body"]["purchased_at"],
            extra["purchased_at"]
        );
    }

    let item = register_with(
        sc(130),
        Some(HARVEST),
        PRODUCT,
        json!({ "purchased_at": "2026-03-10T11:00:00-03:00" }),
    );
    let shown = preview(&server, json!([item])).await;
    assert_eq!(
        shown["items"][0]["lines"],
        json!([
            "Empresa: Fazenda Boa",
            line("30,00", "100,00"),
            agreed,
            NOTE_UNANSWERED
        ])
    );
    let answer = apply_as(&server, FULL, &shown).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    assert_eq!(
        state.lock().unwrap().posted[0]["purchased_at"],
        "2026-03-10T11:00:00-03:00"
    );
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
