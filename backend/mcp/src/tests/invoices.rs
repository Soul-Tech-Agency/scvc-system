use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use reqwest::Method;
use serde_json::{Value, json};

use super::writes::{Shared, write, write_api};
use super::{FULL, server_with};
use crate::writes::write_timeout;

const SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000040";
const PRODUCTION_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000041";
const PENDING_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000042";
const BOOM_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000043";
const AUTHORIZED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000050";
const REJECTED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000051";
const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

type Asked = Arc<Mutex<Vec<Value>>>;

fn preview_data(operation: &str, sale: &str, environment: &str) -> Value {
    json!({
        "operation": operation, "sale_id": sale,
        "invoice_id": if operation == "retry" { json!(REJECTED) } else { Value::Null },
        "environment": environment, "series": 1,
        "expected_number": if operation == "retry" { 7 } else { 12 },
        "buyer_name": "João da Silva",
        "tax_rule": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000060", "name": "Venda a produtor rural dentro do estado" },
        "document": {
            "environment": environment, "series": 1, "nature": "Venda de produção",
            "destination": "in_state",
            "items": [{
                "product_code": "p", "description": "Milho em grão", "ncm": "10059010", "unit": "KG",
                "cfop": "5101", "quantity_grams": 30_000_000, "unit_price": 217, "value": 6_500_000,
                "taxes": { "from": "accountant" },
            }],
            "transport": { "mode": "by_issuer", "carrier": { "name": "Transportes Sul" }, "plates": [] },
            "installments": [{ "number": "001", "due_on": "2026-11-10", "amount": 6_500_000 }],
            "total": 6_500_000,
            "additional_info": "Pedido 123",
        },
        "notes": ["A placa do caminhão ainda não vai na nota."],
        "document_sha256": HASH,
    })
}

fn note(id: &str, status: &str) -> Value {
    json!({ "data": {
        "id": id, "number": "12", "series": "1", "recipient_name": "João da Silva",
        "total": 6_500_000, "issued_on": "2026-11-03",
        "access_key": "41261011222333000181550010000000121000000012",
        "issue": {
            "status": status, "environment": "homologation",
            "answers": [{ "code": "539", "message": "Duplicidade de NF-e" }],
        },
    } })
}

fn invoices(
    ledger: Shared,
    asked: Asked,
    issued_status: &'static str,
) -> impl FnOnce(String) -> Router {
    move |resource| {
        let issues = ledger.clone();
        let retries = ledger.clone();
        let cancels = ledger.clone();
        let previews = asked.clone();
        let retry_previews = asked;
        write_api(resource, ledger)
            .route(
                "/invoices/issue/preview",
                post(move |Json(body): Json<Value>| {
                    previews.lock().unwrap().push(body.clone());
                    async move {
                        let sale = body["sale_id"].as_str().unwrap_or_default().to_owned();
                        if sale == PENDING_SALE {
                            return (
                                StatusCode::UNPROCESSABLE_ENTITY,
                                Json(json!({ "error": { "code": "nfe_data_pending", "message": "Os impostos ainda não foram definidos." } })),
                            )
                                .into_response();
                        }
                        let environment = if sale == PRODUCTION_SALE { "production" } else { "homologation" };
                        Json(json!({ "data": preview_data("issue", &sale, environment) })).into_response()
                    }
                }),
            )
            .route(
                "/invoices/{id}/retry/preview",
                post(move |Path(_id): Path<String>, Json(body): Json<Value>| {
                    retry_previews.lock().unwrap().push(body);
                    async move { Json(json!({ "data": preview_data("retry", SALE, "homologation") })) }
                }),
            )
            .route(
                "/invoices/issue",
                post(move |headers: HeaderMap, Json(body): Json<Value>| {
                    let ledger = issues.clone();
                    async move {
                        if body["sale_id"] == BOOM_SALE {
                            return StatusCode::BAD_GATEWAY.into_response();
                        }
                        write(ledger, headers, "POST", "/invoices/issue".to_owned(), body).await
                    }
                }),
            )
            .route(
                "/invoices/{id}/retry",
                post(move |headers: HeaderMap, Path(id): Path<String>, Json(body): Json<Value>| {
                    write(retries.clone(), headers, "POST", format!("/invoices/{id}/retry"), body)
                }),
            )
            .route(
                "/invoices/{id}/cancel",
                post(move |headers: HeaderMap, Path(id): Path<String>, Json(body): Json<Value>| {
                    write(cancels.clone(), headers, "POST", format!("/invoices/{id}/cancel"), body)
                }),
            )
            .route(
                "/invoices/{id}",
                get(move |Path(id): Path<String>| async move {
                    let status = match id.as_str() {
                        AUTHORIZED => "authorized",
                        REJECTED => "rejected",
                        _ => issued_status,
                    };
                    Json(note(&id, status))
                }),
            )
    }
}

async fn server(issued_status: &'static str) -> (super::Server, Shared, Asked) {
    let ledger = Shared::default();
    let asked = Asked::default();
    let server = server_with(invoices(ledger.clone(), asked.clone(), issued_status)).await;
    (server, ledger, asked)
}

async fn call(server: &super::Server, tool: &str, arguments: Value) -> (bool, Value) {
    let (is_error, text) = server.call_as(FULL, tool, arguments).await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

async fn preview(server: &super::Server, items: Value) -> (bool, Value) {
    call(server, "preview_write", json!({ "items": items })).await
}

fn issue(sale: &str) -> Value {
    json!({ "operation_id": "fiscal_invoice_issue", "body": { "sale_id": sale, "additional_info": "Pedido 123" } })
}

fn lines(answer: &Value) -> Vec<String> {
    answer["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn an_issue_preview_shows_the_note_and_ends_with_the_sefaz_line() {
    let (server, ledger, asked) = server("authorized").await;

    for (sale, environment) in [
        (
            SALE,
            "Ambiente de homologação: a nota é de teste e não tem valor fiscal.",
        ),
        (
            PRODUCTION_SALE,
            "Ambiente: produção. A nota tem valor fiscal.",
        ),
    ] {
        let (error, answer) = preview(&server, json!([issue(sale)])).await;
        assert!(!error, "{answer}");
        let lines = lines(&answer);
        assert_eq!(lines[0], "Empresa: Fazenda Boa");
        assert_eq!(lines[1], "Emitir nota fiscal da venda para João da Silva");
        assert_eq!(lines[2], environment);
        assert!(
            lines.contains(
                &"Milho em grão: 30.000 kg a R$ 2,17/kg, R$ 65.000,00; CFOP 5101, NCM 10059010"
                    .to_owned()
            ),
            "{lines:?}"
        );
        assert!(lines.contains(&"Total: R$ 65.000,00".to_owned()));
        assert!(lines.contains(&"Parcela 001: R$ 65.000,00 em 10/11/2026".to_owned()));
        assert!(lines.contains(
            &"Frete por conta do emitente (CIF), transportadora Transportes Sul".to_owned()
        ));
        assert!(
            lines.contains(&"Regra fiscal: Venda a produtor rural dentro do estado".to_owned())
        );
        assert!(lines.contains(&"A placa do caminhão ainda não vai na nota.".to_owned()));
        assert_eq!(lines.last().unwrap(), "Emitir envia a nota à SEFAZ");
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("não volta para as telas"))
        );
        assert!(answer["items"][0].get("before").is_none(), "{answer}");
        assert!(
            answer["items"][0]["detail"]
                .get("document_sha256")
                .is_none()
        );
        assert_eq!(
            answer["items"][0]["detail"]["document"]["items"][0]["taxes"]["from"],
            "accountant"
        );
        assert_eq!(answer["apply"]["items"][0]["body"]["document_sha256"], HASH);
    }
    assert_eq!(ledger.lock().unwrap().previews.len(), 2);
    assert_eq!(
        asked.lock().unwrap()[0],
        json!({ "sale_id": SALE, "additional_info": "Pedido 123" })
    );
}

#[tokio::test]
async fn a_hash_sent_by_the_model_is_replaced_by_the_preview_s() {
    let (server, ledger, asked) = server("authorized").await;
    let mut item = issue(SALE);
    item["body"]["document_sha256"] = json!("0".repeat(64));

    let (error, answer) = preview(&server, json!([item])).await;

    assert!(!error, "{answer}");
    assert_eq!(answer["apply"]["items"][0]["body"]["document_sha256"], HASH);
    assert_eq!(
        ledger.lock().unwrap().previews[0][0]["body"]["document_sha256"],
        HASH
    );
    assert!(asked.lock().unwrap()[0].get("document_sha256").is_none());
}

#[tokio::test]
async fn a_failing_check_registers_nothing_and_says_why_with_a_hint() {
    let (server, ledger, _) = server("authorized").await;

    let (error, answer) = preview(&server, json!([issue(PENDING_SALE)])).await;

    assert!(!error, "{answer}");
    assert_eq!(answer["apply"], Value::Null);
    let item = &answer["items"][0];
    assert_eq!(item["ready"], false);
    assert_eq!(item["check"]["code"], "nfe_data_pending");
    assert_eq!(
        item["check"]["message"],
        "Os impostos ainda não foram definidos."
    );
    assert_eq!(
        item["check"]["hint"],
        "Os dados fiscais ainda dependem do contador; não há o que fazer pelo assistente."
    );
    assert!(lines(&answer).contains(
        &"A nota não pode ser emitida agora: Os impostos ainda não foram definidos.".to_owned()
    ));
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_retry_preview_names_the_rejected_note_and_ends_with_its_sefaz_line() {
    let (server, _, asked) = server("authorized").await;

    let (error, answer) = preview(
        &server,
        json!([{ "operation_id": "fiscal_invoice_retry", "path_params": { "id": REJECTED } }]),
    )
    .await;

    assert!(!error, "{answer}");
    let lines = lines(&answer);
    assert_eq!(lines[1], "Reenviar a nota 1-7 rejeitada");
    assert_eq!(lines.last().unwrap(), "Reenviar envia a nota à SEFAZ");
    assert_eq!(
        answer["apply"]["items"][0]["path"],
        format!("/invoices/{REJECTED}/retry")
    );
    assert_eq!(
        answer["apply"]["items"][0]["body"],
        json!({ "document_sha256": HASH })
    );
    assert_eq!(asked.lock().unwrap()[0], json!({}));
}

#[tokio::test]
async fn a_cancel_preview_says_it_goes_to_sefaz_and_not_that_it_leaves_the_screens() {
    let (server, ledger, _) = server("authorized").await;
    let reason = "Venda desfeita a pedido do comprador";

    let (error, answer) = preview(
        &server,
        json!([{ "operation_id": "fiscal_invoice_cancel", "path_params": { "id": AUTHORIZED }, "body": { "reason": reason } }]),
    )
    .await;

    assert!(!error, "{answer}");
    let lines = lines(&answer);
    assert_eq!(
        lines[1..],
        [
            "Cancelar a nota 1-12 de João da Silva, R$ 65.000,00, emitida em 03/11/2026".to_owned(),
            "Chave de acesso: 41261011222333000181550010000000121000000012".to_owned(),
            "Ambiente de homologação: a nota é de teste e não tem valor fiscal.".to_owned(),
            format!("Motivo: {reason}"),
            "O cancelamento é enviado à SEFAZ e não pode ser desfeito".to_owned(),
        ]
    );
    assert!(answer["apply"].is_object());
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);

    let (error, blocked) = preview(
        &server,
        json!([{ "operation_id": "fiscal_invoice_cancel", "path_params": { "id": REJECTED }, "body": { "reason": reason } }]),
    )
    .await;
    assert!(!error, "{blocked}");
    assert_eq!(blocked["apply"], Value::Null);
    assert_eq!(blocked["items"][0]["ready"], false);
    assert_eq!(
        blocked["items"][0]["check"]["code"],
        "invoice_not_authorized"
    );
    assert_eq!(
        blocked["items"][0]["check"]["message"],
        "Só uma nota autorizada pela SEFAZ pode ser cancelada."
    );
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);
}

#[tokio::test]
async fn an_issue_goes_alone_in_its_confirmation() {
    let (server, ledger, _) = server("authorized").await;

    for items in [
        json!([issue(SALE), issue(PRODUCTION_SALE)]),
        json!([issue(SALE), { "operation_id": "party_partner_register", "body": { "name": "Ana", "phone": "(14) 98888-7777", "document": "52998224725", "types": ["producer"] } }]),
    ] {
        let (error, answer) = preview(&server, items).await;
        assert!(error, "{answer}");
        assert_eq!(
            answer,
            "Operações sensíveis vão sozinhas na confirmação. Envie uma por vez."
        );
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

async fn previewed_apply(server: &super::Server, sale: &str) -> Value {
    let (error, answer) = preview(server, json!([issue(sale)])).await;
    assert!(!error, "{answer}");
    answer["apply"].clone()
}

#[tokio::test]
async fn a_done_issue_reads_the_note_and_reports_what_sefaz_said() {
    for (status, message) in [
        ("authorized", "Nota autorizada.".to_owned()),
        (
            "processing",
            "Nota enviada. Aguardando a SEFAZ; o sistema confere a cada 5 minutos. Consulte a nota em instantes.".to_owned(),
        ),
        (
            "rejected",
            "A SEFAZ rejeitou a nota: 539 · Duplicidade de NF-e. O número 12 continua reservado; corrija o que a SEFAZ apontou e use Reenviar nota fiscal rejeitada.".to_owned(),
        ),
        (
            "denied",
            "A SEFAZ denegou a nota: 539 · Duplicidade de NF-e. Esta nota não pode ser enviada de novo. Fale com o seu contador.".to_owned(),
        ),
    ] {
        let (server, ledger, _) = server(status).await;
        let apply = previewed_apply(&server, SALE).await;

        let (error, answer) = call(&server, "apply_confirmed", apply.clone()).await;
        assert!(!error, "{answer}");
        let item = &answer["items"][0];
        assert_eq!(item["status"], "done", "{status}");
        assert_eq!(item["message"], message, "{status}");
        assert_eq!(item["invoice"]["status"], status);
        assert_eq!(item["invoice"]["number"], "12");
        assert_eq!(item["invoice"]["environment"], "homologation");
        assert_eq!(item["invoice"]["access_key"], "41261011222333000181550010000000121000000012");

        let (error, again) = call(&server, "apply_confirmed", apply).await;
        assert!(!error, "{again}");
        assert_eq!(again["items"][0]["status"], "done");
        assert_eq!(ledger.lock().unwrap().runs, 1, "a replay runs nothing twice");
    }
}

#[tokio::test]
async fn an_issue_whose_answer_never_came_is_unconfirmed_with_the_sale_s_notes_to_check() {
    let (server, _, _) = server("authorized").await;
    let apply = previewed_apply(&server, BOOM_SALE).await;

    let (error, answer) = call(&server, "apply_confirmed", apply).await;

    assert!(!error, "{answer}");
    let item = &answer["items"][0];
    assert_eq!(item["status"], "unconfirmed");
    assert_eq!(
        item["message"],
        "Não confirmado; confira na tela. A nota pode ter sido enviada. Consulte as notas da venda antes de gerar outra prévia."
    );
    assert_eq!(
        item["check"],
        json!({ "operation_id": "fiscal_invoice_list", "query": { "operation": "sale", "operation_id": BOOM_SALE } })
    );
}

#[test]
fn only_the_note_s_writes_wait_for_sefaz() {
    let long = std::time::Duration::from_secs(170);
    let short = std::time::Duration::from_secs(30);
    assert_eq!(write_timeout(&Method::POST, "/invoices/issue"), long);
    assert_eq!(
        write_timeout(&Method::POST, &format!("/invoices/{REJECTED}/retry")),
        long
    );
    assert_eq!(
        write_timeout(&Method::POST, &format!("/invoices/{AUTHORIZED}/cancel")),
        long
    );
    for (method, path) in [
        (Method::POST, "/invoices/issue/preview".to_owned()),
        (Method::POST, format!("/invoices/{REJECTED}/retry/preview")),
        (Method::PATCH, format!("/invoices/{AUTHORIZED}")),
        (Method::DELETE, format!("/invoices/{AUTHORIZED}")),
        (Method::POST, "/invoices/x/cancel".to_owned()),
        (Method::POST, "/partners".to_owned()),
        (Method::PUT, "/invoices/issue".to_owned()),
    ] {
        assert_eq!(write_timeout(&method, &path), short, "{method} {path}");
    }
}
