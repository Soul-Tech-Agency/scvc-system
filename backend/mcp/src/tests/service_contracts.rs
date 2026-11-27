//! ADR 0034 D9.1, D9.2 (Delta 12): the service contracts' previews show the withdrawal-fee
//! waiver in pt-BR, and the statement register reads the API's preview, fills
//! `contract_version` and `total`, and shows the contract, client, ticket count and total.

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
    let waived = id == WAIVED;
    json!({ "data": {
        "id": id, "number": "005/2026", "version": 4,
        "partner_id": PARTNER,
        "partner_name": if id == NAMELESS { Value::Null } else { json!("Porto Cereais") },
        "waives_withdrawal_fee": waived,
        "waives_withdrawal_fee_until": if waived { json!("2026-12-31") } else { Value::Null },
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

fn register_body(waives: bool) -> Value {
    json!({
        "partner_id": PARTNER,
        "product_id": FIRST,
        "harvest_id": SECOND,
        "payment_modality": "on_delivery",
        "delivery_from": "2026-11-01",
        "delivery_until": "2026-11-30",
        "waives_withdrawal_fee": waives,
        "waives_withdrawal_fee_until": if waives { json!("2026-12-31") } else { Value::Null },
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
async fn a_contract_register_with_the_waiver_shows_its_end_date() {
    let (server, _) = server().await;

    let (is_error, shown) = preview(
        &server,
        json!({ "operation_id": "finance_service_contract_register", "body": register_body(true) }),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert_eq!(
        waiver_lines(&shown),
        ["Isenta da taxa de retirada até 31/12/2026"]
    );
}

#[tokio::test]
async fn a_contract_register_without_the_waiver_shows_no_waiver_line() {
    let (server, _) = server().await;

    let (is_error, shown) = preview(
        &server,
        json!({ "operation_id": "finance_service_contract_register", "body": register_body(false) }),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert!(waiver_lines(&shown).is_empty(), "{shown}");
}

#[tokio::test]
async fn an_update_of_a_waived_contract_shows_the_waiver_even_when_it_does_not_change() {
    let (server, _) = server().await;

    let shown = update(&server, WAIVED, json!({ "notes": "Safra nova" })).await;

    assert_eq!(
        waiver_lines(&shown),
        ["Isenta da taxa de retirada até 31/12/2026"]
    );
}

#[tokio::test]
async fn an_update_that_moves_the_waiver_shows_the_date_before() {
    let (server, _) = server().await;

    let shown = update(
        &server,
        WAIVED,
        json!({ "waives_withdrawal_fee_until": "2027-01-15" }),
    )
    .await;

    assert_eq!(
        waiver_lines(&shown),
        ["Isenta da taxa de retirada até 15/01/2027 (antes: 31/12/2026)"]
    );
}

#[tokio::test]
async fn an_update_that_turns_the_waiver_on_says_there_was_none() {
    let (server, _) = server().await;

    let shown = update(
        &server,
        CHARGED,
        json!({ "waives_withdrawal_fee": true, "waives_withdrawal_fee_until": "2026-12-31" }),
    )
    .await;

    assert_eq!(
        waiver_lines(&shown),
        ["Isenta da taxa de retirada até 31/12/2026 (antes: sem isenção)"]
    );
}

#[tokio::test]
async fn an_update_that_turns_the_waiver_off_says_it_ended() {
    let (server, _) = server().await;

    let shown = update(
        &server,
        WAIVED,
        json!({ "waives_withdrawal_fee": false, "waives_withdrawal_fee_until": null }),
    )
    .await;

    assert_eq!(
        waiver_lines(&shown),
        ["Isenção da taxa de retirada encerrada (antes: isenta até 31/12/2026)"]
    );
}

#[tokio::test]
async fn an_update_without_the_waiver_before_or_after_shows_no_waiver_line() {
    let (server, _) = server().await;

    let shown = update(&server, CHARGED, json!({ "notes": "Safra nova" })).await;

    assert!(waiver_lines(&shown).is_empty(), "{shown}");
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
        lines.contains(&"Ticket 7002: Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem.".to_owned()),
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
