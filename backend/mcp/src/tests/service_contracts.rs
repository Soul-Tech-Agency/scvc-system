//! ADR 0034 D9.1, D9.2 (Delta 12), D15.5: the service contracts' previews refuse the old
//! withdrawal-fee waiver fields and show no waiver line, and the statement register reads the
//! API's preview, fills `contract_version` and `total`, and shows the contract, client, ticket
//! count and total.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const WAIVED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a1";
const CHARGED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a2";
const OK: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a3";
const FLAGGED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a4";
const CLOSED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a5";
const MISSING: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a6";
const SHORT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a7";
const NAMELESS: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a8";
const FIRST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b1";
const SECOND: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b2";
const CATEGORY: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b3";
const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b4";
const REFUSED: &str =
    "Há tickets que não podem entrar na medição. Tire-os da lista e faça a prévia de novo.";

type Asked = Arc<Mutex<Vec<Value>>>;

fn contract(id: &str) -> Value {
    json!({ "data": {
        "id": id, "number": "005/2026", "version": 4,
        "partner_id": PARTNER,
        "partner_name": if id == NAMELESS { Value::Null } else { json!("Porto Cereais") },
        "notes": null,
    } })
}

fn statement_preview(body: &Value) -> Response {
    let id = body["service_contract_id"].as_str().unwrap_or_default();
    match id {
        MISSING => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": { "code": "not_found", "message": "Contrato de serviço não encontrado." } })),
        )
            .into_response(),
        CLOSED => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": { "code": "service_contract_closed", "message": "O contrato está encerrado." } })),
        )
            .into_response(),
        _ => {
            let (flagged, billable) = match id {
                FLAGGED => (
                    json!([
                        { "ticket_id": SECOND, "code": "ticket_moisture_ambiguous", "scale_code": "7002", "second_weighing_at": null },
                        { "ticket_id": FIRST, "code": "ticket_billed", "scale_code": null, "second_weighing_at": null },
                    ]),
                    json!([]),
                ),
                SHORT => (json!([]), json!([FIRST])),
                _ => (json!([]), json!([SECOND, FIRST])),
            };
            Json(json!({ "data": {
                "contract_version": 7, "truncated": false,
                "items": [{
                    "ticket_id": FIRST, "scale_code": "7001", "second_weighing_at": "2026-11-10T14:00:00Z",
                    "service_type": "drying", "pricing": "per_sack_per_moisture_point", "price": 35,
                    "base_moisture": "14", "basis_weight_grams": 29_400_000, "measured_moisture": "18.5",
                    "moisture_points": "4.5", "value": 123_456,
                }],
                "flagged": flagged, "billable_ticket_ids": billable, "total": 275_000,
            } }))
            .into_response()
        }
    }
}

async fn grain_merchant(headers: HeaderMap) -> Response {
    if !super::authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({ "data": {
        "name": "Armazém Norte", "kind": "grain_merchant", "document": "11222333000181",
        "membership": { "role": "owner", "permissions": [] },
    }}))
    .into_response()
}

async fn server() -> (super::Server, Asked) {
    let asked = Asked::default();
    let previews = asked.clone();
    let server = server_with(move |resource| {
        Router::new()
            .route("/company", get(grain_merchant))
            .fallback_service(
                write_api(resource, Shared::default())
                    .route(
                        "/service-contracts/{id}",
                        get(|Path(id): Path<String>| async move { Json(contract(&id)) }),
                    )
                    .route(
                        "/service-statements/preview",
                        post(move |Json(body): Json<Value>| {
                            previews.lock().unwrap().push(body.clone());
                            async move { statement_preview(&body) }
                        }),
                    ),
            )
    })
    .await;
    (server, asked)
}

async fn preview(server: &super::Server, item: Value) -> (bool, Value) {
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [item] }),
        )
        .await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn lines(shown: &Value) -> Vec<String> {
    shown["items"][0]["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line.as_str().map(str::to_owned))
        .collect()
}

fn waiver_lines(shown: &Value) -> Vec<String> {
    lines(shown)
        .into_iter()
        .filter(|line| line.contains("taxa de retirada"))
        .collect()
}

fn register_body() -> Value {
    json!({
        "partner_id": PARTNER,
        "product_id": FIRST,
        "harvest_id": SECOND,
        "payment_modality": "on_delivery",
        "delivery_from": "2026-11-01",
        "delivery_until": "2026-11-30",
        "lines": [{ "service_type": "cleaning", "pricing": "per_sack", "price": 150 }],
    })
}

async fn update(server: &super::Server, id: &str, mut body: Value) -> Value {
    body["version"] = json!(4);
    let (is_error, shown) = preview(
        server,
        json!({ "operation_id": "finance_service_contract_update", "path_params": { "id": id }, "body": body }),
    )
    .await;
    assert!(!is_error, "{shown}");
    shown
}

fn statement(contract: &str) -> Value {
    json!({
        "operation_id": "finance_service_statement_register",
        "body": {
            "service_contract_id": contract,
            "ticket_ids": [FIRST, SECOND],
            "issued_on": "2026-11-20",
            "category_id": CATEGORY,
        },
    })
}

#[tokio::test]
async fn a_contract_register_or_update_with_an_old_waiver_field_is_refused() {
    let (server, _) = server().await;

    for field in ["waives_withdrawal_fee", "waives_withdrawal_fee_until"] {
        let mut body = register_body();
        body[field] = json!(null);
        let (is_error, shown) = preview(
            &server,
            json!({ "operation_id": "finance_service_contract_register", "body": body }),
        )
        .await;
        assert!(is_error, "{field}: {shown}");
        assert!(
            shown
                .to_string()
                .contains(&format!("body: campo desconhecido {field}.")),
            "{shown}"
        );

        let (is_error, shown) = preview(
            &server,
            json!({
                "operation_id": "finance_service_contract_update",
                "path_params": { "id": WAIVED },
                "body": { "version": 4, field: null },
            }),
        )
        .await;
        assert!(is_error, "{field}: {shown}");
        assert!(
            shown
                .to_string()
                .contains(&format!("body: campo desconhecido {field}.")),
            "{shown}"
        );
    }
}

#[tokio::test]
async fn a_contract_register_or_update_shows_no_waiver_line() {
    let (server, _) = server().await;

    let (is_error, shown) = preview(
        &server,
        json!({ "operation_id": "finance_service_contract_register", "body": register_body() }),
    )
    .await;
    assert!(!is_error, "{shown}");
    assert!(waiver_lines(&shown).is_empty(), "{shown}");

    for id in [WAIVED, CHARGED] {
        let shown = update(&server, id, json!({ "notes": "Safra nova" })).await;
        assert!(waiver_lines(&shown).is_empty(), "{shown}");
    }
}

#[tokio::test]
async fn the_statement_register_previews_with_only_the_contract_and_tickets_and_fills_version_and_total()
 {
    let (server, asked) = server().await;

    let (is_error, shown) = preview(&server, statement(OK)).await;

    assert!(!is_error, "{shown}");
    assert_eq!(
        asked.lock().unwrap().as_slice(),
        [json!({ "service_contract_id": OK, "ticket_ids": [FIRST, SECOND] })]
    );
    let body = &shown["apply"]["items"][0]["body"];
    assert_eq!(body["contract_version"], 7, "{shown}");
    assert_eq!(body["total"], 275_000, "{shown}");
    assert_eq!(body["ticket_ids"], json!([FIRST, SECOND]));
    assert_eq!(body["issued_on"], "2026-11-20");
}

#[tokio::test]
async fn the_statement_register_shows_contract_client_tickets_and_total_and_nothing_of_a_ticket() {
    let (server, _) = server().await;

    let (_, shown) = preview(&server, statement(OK)).await;

    let lines = lines(&shown);
    for expected in [
        "Contrato nº 005/2026",
        "Cliente: Porto Cereais",
        "Tickets: 2",
        "Total: R$ 2.750,00",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "{expected}: {lines:?}"
        );
    }
    let shown_text = lines.join("\n");
    for hidden in ["29400000", "29.400", "18.5", "18,5", "1.234,56"] {
        assert!(!shown_text.contains(hidden), "{hidden}: {shown_text}");
    }
    assert!(shown["items"][0].get("detail").is_none(), "{shown}");
}

#[tokio::test]
async fn the_statement_register_of_a_client_not_found_says_so() {
    let (server, _) = server().await;

    let (_, shown) = preview(&server, statement(NAMELESS)).await;

    assert!(
        lines(&shown).contains(&"Cliente: não encontrado".to_owned()),
        "{shown}"
    );
}

#[tokio::test]
async fn a_statement_preview_404_fails_the_tool_with_the_api_message() {
    let (server, _) = server().await;

    let (is_error, shown) = preview(&server, statement(MISSING)).await;

    assert!(is_error, "{shown}");
    assert!(
        shown
            .to_string()
            .contains("Contrato de serviço não encontrado."),
        "{shown}"
    );
}

#[tokio::test]
async fn a_statement_preview_422_blocks_with_its_code_and_message() {
    let (server, _) = server().await;

    let (is_error, shown) = preview(&server, statement(CLOSED)).await;

    assert!(!is_error, "{shown}");
    let item = &shown["items"][0];
    assert_eq!(item["ready"], false, "{shown}");
    assert_eq!(item["check"]["code"], "service_contract_closed");
    assert_eq!(item["check"]["message"], "O contrato está encerrado.");
    assert!(shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn flagged_tickets_block_the_statement_with_one_line_per_ticket() {
    let (server, _) = server().await;

    let (is_error, shown) = preview(&server, statement(FLAGGED)).await;

    assert!(!is_error, "{shown}");
    let item = &shown["items"][0];
    assert_eq!(item["ready"], false, "{shown}");
    assert_eq!(item["check"]["code"], "ticket_moisture_ambiguous");
    assert_eq!(item["check"]["message"], REFUSED);
    let lines = lines(&shown);
    assert!(
        lines.contains(&"Ticket 7002: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem.".to_owned()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&format!("Ticket {FIRST}: já está em outra medição")),
        "{lines:?}"
    );
    assert!(shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn a_billable_list_other_than_the_asked_one_blocks_the_statement() {
    let (server, _) = server().await;

    let (is_error, shown) = preview(&server, statement(SHORT)).await;

    assert!(!is_error, "{shown}");
    assert_eq!(shown["items"][0]["ready"], false, "{shown}");
    assert_eq!(shown["items"][0]["check"]["message"], REFUSED);
    assert!(shown["apply"].is_null(), "{shown}");
}

#[tokio::test]
async fn the_statement_register_refuses_a_version_or_total_sent_by_the_assistant() {
    let (server, asked) = server().await;
    for field in ["contract_version", "total"] {
        let mut item = statement(OK);
        item["body"][field] = json!(1);

        let (is_error, shown) = preview(&server, item).await;

        assert!(is_error, "{field}: {shown}");
        assert!(shown.to_string().contains(field), "{field}: {shown}");
    }
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn describe_operation_hides_the_filled_fields_of_the_statement_register() {
    let (server, _) = server().await;

    let (is_error, text) = server
        .call_as(
            FULL,
            "describe_operation",
            json!({ "operation_id": "finance_service_statement_register" }),
        )
        .await;

    assert!(!is_error, "{text}");
    let described: Value = serde_json::from_str(&text).unwrap();
    let body = &described["body"];
    assert!(body["properties"]["ticket_ids"].is_object(), "{body}");
    for field in ["contract_version", "total"] {
        assert!(body["properties"].get(field).is_none(), "{field}: {body}");
        assert!(
            !body["required"].as_array().unwrap().contains(&json!(field)),
            "{field}: {body}"
        );
    }
}

#[tokio::test]
async fn the_statement_preview_is_no_read_tool() {
    let (server, _) = server().await;

    let (is_error, reads) = server
        .call_as(
            FULL,
            "list_read_operations",
            json!({ "company_id": COMPANY }),
        )
        .await;

    assert!(!is_error, "{reads}");
    assert!(reads.contains("finance_service_statement_get"), "{reads}");
    assert!(
        !reads.contains("finance_service_statement_preview"),
        "{reads}"
    );
}

#[tokio::test]
async fn the_statement_register_counts_a_repeated_ticket_once() {
    let (server, _) = server().await;
    let mut item = statement(SHORT);
    item["body"]["ticket_ids"] = json!([FIRST, FIRST]);

    let (is_error, shown) = preview(&server, item).await;

    assert!(!is_error, "{shown}");
    let lines = lines(&shown);
    assert!(lines.contains(&"Tickets: 1".to_owned()), "{lines:?}");
    assert!(!lines.contains(&"Tickets: 2".to_owned()), "{lines:?}");
}

const CHARGE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d1";
const FEELESS: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d2";
const DISMISSED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d3";
const HIDDEN_NUMBER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d4";
const OLD_REASON: &str = "Motivo antigo do sócio João";
const NEW_REASON: &str = "Cliente parceiro, combinado com o João por telefone";

fn charge(id: &str) -> Value {
    json!({ "data": {
        "id": id, "version": 3,
        "service_contract_id": FIRST,
        "service_contract_number": if id == HIDDEN_NUMBER { Value::Null } else { json!("005/2026") },
        "partner_id": PARTNER, "partner_name": "Porto Cereais",
        "product_id": SECOND, "product_name": "Soja",
        "quantity": 1_230_000, "original_quantity": 1_800_000, "reduced": true,
        "origin": "ticket_unlinked", "ticket_id": FIRST, "ticket_scale_code": "7001",
        "fee_per_sack": if id == FEELESS { Value::Null } else { json!(350) },
        "value": if id == FEELESS { Value::Null } else { json!(7_175) },
        "status": if id == DISMISSED { "dismissed" } else { "pending" },
        "due_on": null,
        "proposed_due_on": if id == DISMISSED { Value::Null } else { json!("2026-12-09") },
        "reason": if id == DISMISSED { json!(OLD_REASON) } else { Value::Null },
        "cancel_cause": null,
        "created_by": null, "created_by_name": null,
        "decided_by": null, "decided_by_name": null, "decided_at": null,
        "reductions": [],
        "created_at": "2026-12-01T12:00:00Z",
    } })
}

async fn charge_server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = ledger.clone();
    let server = server_with(move |resource| {
        Router::new()
            .route("/company", get(grain_merchant))
            .fallback_service(write_api(resource, shared.clone()).route(
                "/waiver-shortfall-charges/{id}",
                get(|Path(id): Path<String>| async move { Json(charge(&id)) }),
            ))
    })
    .await;
    (server, ledger)
}

async fn charge_preview(server: &super::Server, action: &str, id: &str, body: Value) -> Value {
    let (is_error, shown) = preview(
        server,
        json!({
            "operation_id": format!("finance_waiver_shortfall_charge_{action}"),
            "path_params": { "id": id },
            "body": body,
        }),
    )
    .await;
    assert!(!is_error, "{shown}");
    shown
}

fn charge_lines(shown: &Value) -> Vec<String> {
    lines(shown)
        .into_iter()
        .filter(|line| !line.starts_with("Empresa:"))
        .collect()
}

#[tokio::test]
async fn an_approval_shows_the_client_contract_sacks_fee_value_and_the_proposed_due_date_it_saves()
{
    let (server, _) = charge_server().await;

    let shown = charge_preview(&server, "approve", CHARGE, json!({ "version": 3 })).await;

    assert_eq!(
        charge_lines(&shown),
        [
            "Cliente: Porto Cereais",
            "Contrato de serviço: 005/2026",
            "Sacas: 20,50 sc",
            "Taxa por saca: R$ 3,50",
            "Valor: R$ 71,75 (conta a receber do cliente)",
            "Vencimento: 09/12/2026",
        ]
    );
    assert_eq!(shown["apply"]["items"][0]["body"]["due_on"], "2026-12-09");
    assert_eq!(shown["items"][0]["after"]["due_on"], "2026-12-09");
}

#[tokio::test]
async fn an_approval_shows_the_fee_and_due_date_the_member_typed() {
    let (server, _) = charge_server().await;

    let shown = charge_preview(
        &server,
        "approve",
        FEELESS,
        json!({ "version": 3, "fee_per_sack": 1_000, "due_on": "2026-12-20" }),
    )
    .await;

    assert_eq!(
        charge_lines(&shown)[2..],
        [
            "Sacas: 20,50 sc",
            "Taxa por saca: R$ 10,00",
            "Valor: R$ 205,00 (conta a receber do cliente)",
            "Vencimento: 20/12/2026",
        ]
    );
}

#[tokio::test]
async fn an_approval_without_a_fee_says_the_fee_is_missing_and_hides_a_number_the_api_hid() {
    let (server, _) = charge_server().await;

    let shown = charge_preview(&server, "approve", FEELESS, json!({ "version": 3 })).await;
    assert!(
        charge_lines(&shown)
            .contains(&"Taxa por saca: não informada (a aprovação pede a taxa)".to_owned()),
        "{shown}"
    );

    let shown = charge_preview(&server, "approve", HIDDEN_NUMBER, json!({ "version": 3 })).await;
    assert!(
        !charge_lines(&shown)
            .iter()
            .any(|line| line.starts_with("Contrato de serviço")),
        "{shown}"
    );
}

#[tokio::test]
async fn a_decided_charge_blocks_the_preview_and_registers_nothing() {
    let (server, ledger) = charge_server().await;

    let shown = charge_preview(
        &server,
        "dismiss",
        DISMISSED,
        json!({ "version": 3, "reason": NEW_REASON }),
    )
    .await;

    assert_eq!(
        shown["items"][0]["check"]["code"],
        "shortfall_charge_decided"
    );
    assert!(shown["apply"].is_null(), "{shown}");
    assert!(ledger.lock().unwrap().previews.is_empty());
    assert!(!shown.to_string().contains(OLD_REASON), "{shown}");
    assert!(!shown.to_string().contains(NEW_REASON), "{shown}");
}

#[tokio::test]
async fn a_dismissal_shows_the_charge_and_never_the_reason_text_but_still_sends_it() {
    let (server, ledger) = charge_server().await;

    let shown = charge_preview(
        &server,
        "dismiss",
        CHARGE,
        json!({ "version": 3, "reason": NEW_REASON }),
    )
    .await;

    assert_eq!(
        charge_lines(&shown),
        [
            "Cliente: Porto Cereais",
            "Contrato de serviço: 005/2026",
            "Sacas: 20,50 sc",
            "Valor que deixa de ser cobrado: R$ 71,75",
            "Motivo da dispensa: informado (o texto não aparece na prévia)",
        ]
    );
    let mut previewed = shown.clone();
    let sent = previewed["apply"].take();
    assert!(!previewed.to_string().contains(NEW_REASON), "{previewed}");
    assert!(
        shown["items"][0]["after"].get("reason").is_none(),
        "{shown}"
    );
    assert!(
        shown["items"][0]["before"].get("reason").is_none(),
        "{shown}"
    );
    assert_eq!(sent["items"][0]["body"]["reason"], NEW_REASON);
    let registered = ledger.lock().unwrap().previews.clone();
    assert!(
        !registered[0][0]["summary"].to_string().contains(NEW_REASON),
        "{registered:?}"
    );
}
