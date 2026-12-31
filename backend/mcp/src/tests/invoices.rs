use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json, Response};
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
const REFUSED_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000044";
const RUNNING_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000045";
const ELSEWHERE_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000046";
const NOTED_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000047";
const SEVERAL_SALE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000048";
const BRANCH: &str = "0190a8a8-7b1c-7c3e-8f00-000000000061";
const CHOOSE: &str = "Escolha o CNPJ do comprador para esta nota.";
const SECOND_NOTE: &str =
    "Esta venda já tem a nota 1203, emitida fora do sistema. Confirme para emitir outra.";
const APPROVAL_URL: &str =
    "https://app.example.com/assistente/aprovar?c=0190a8a8-7b1c-7c3e-8f00-000000000099";
const AUTHORIZED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000050";
const REJECTED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000051";
const NOTED_REJECTED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000052";
const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

const ISSUED_TO: &str = "Emitir nota fiscal da venda para João da Silva (52998224725)";

type Asked = Arc<Mutex<Vec<Value>>>;

fn preview_data(operation: &str, sale: &str, environment: &str) -> Value {
    json!({
        "operation": operation, "sale_id": sale,
        "invoice_id": if operation == "retry" { json!(REJECTED) } else { Value::Null },
        "environment": environment, "series": 1,
        "expected_number": if operation == "retry" { 7 } else { 12 },
        "buyer_name": "João da Silva",
        "recipient_document": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000062", "unit_name": null, "document": "52998224725" },
        "vehicles": [],
        "tax_rule": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000060", "name": "Venda a produtor rural dentro do estado" },
        "document": {
            "environment": environment, "series": 1, "nature": "Venda de produção",
            "destination": "in_state",
            "recipient": { "document": "52998224725", "name": "João da Silva" },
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

fn branches() -> Value {
    json!({ "documents": [
        { "id": "0190a8a8-7b1c-7c3e-8f00-000000000063", "unit_name": "Filial Norte", "document": "11222333000262", "missing": [] },
        { "id": BRANCH, "unit_name": "Filial Sul", "document": "11222333000343", "missing": ["address"] },
    ] })
}

/// The preview of a sale whose buyer has the two `branches`.
fn branch_preview(body: &Value) -> Response {
    if body["recipient_document_id"] != BRANCH {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": {
                "code": "recipient_document_required", "field": "recipient_document_id",
                "message": CHOOSE,
            } })),
        )
            .into_response();
    }
    let mut data = preview_data("issue", SEVERAL_SALE, "homologation");
    data["recipient_document"] =
        json!({ "id": BRANCH, "unit_name": "Filial Sul", "document": "11222333000343" });
    data["document"]["recipient"]["document"] = json!("11222333000343");
    data["vehicles"] = json!([
        { "role": "tractor", "plate": "ABC1D23", "uf": "SP", "suggested_uf": null },
        { "role": "trailer", "plate": "DEF4G56", "uf": null, "suggested_uf": null },
    ]);
    Json(json!({ "data": data })).into_response()
}

fn second_note() -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "error": { "code": "sale_has_outside_note", "message": SECOND_NOTE } })),
    )
        .into_response()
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
                        if sale == NOTED_SALE && body["confirm_second_note"] != true {
                            return second_note();
                        }
                        if sale == SEVERAL_SALE {
                            return branch_preview(&body);
                        }
                        let environment = match sale.as_str() {
                            PRODUCTION_SALE => "production",
                            ELSEWHERE_SALE => "elsewhere",
                            _ => "homologation",
                        };
                        Json(json!({ "data": preview_data("issue", &sale, environment) })).into_response()
                    }
                }),
            )
            .route(
                "/invoices/issue/recipients",
                get(|| async { Json(json!({ "data": branches() })) }),
            )
            .route(
                "/invoices/{id}/retry/preview",
                post(move |Path(id): Path<String>, Json(body): Json<Value>| {
                    retry_previews.lock().unwrap().push(body.clone());
                    async move {
                        if id == NOTED_REJECTED && body["confirm_second_note"] != true {
                            return second_note();
                        }
                        Json(json!({ "data": preview_data("retry", SALE, "homologation") })).into_response()
                    }
                }),
            )
            .route(
                "/invoices/issue",
                post(move |headers: HeaderMap, Json(body): Json<Value>| {
                    let ledger = issues.clone();
                    async move {
                        let refusal = |code: &str, message: &str| {
                            (
                                StatusCode::CONFLICT,
                                Json(json!({ "error": { "code": code, "message": message } })),
                            )
                                .into_response()
                        };
                        match body["sale_id"].as_str().unwrap_or_default() {
                            BOOM_SALE => return StatusCode::BAD_GATEWAY.into_response(),
                            PRODUCTION_SALE => {
                                return (
                                    StatusCode::CONFLICT,
                                    Json(json!({ "error": {
                                        "code": "confirmation_awaiting_approval",
                                        "message": "Aprove esta confirmação na tela do sistema antes de continuar.",
                                        "url": APPROVAL_URL,
                                    } })),
                                )
                                    .into_response();
                            }
                            REFUSED_SALE => {
                                return refusal(
                                    "confirmation_refused",
                                    "Você recusou esta confirmação na tela do sistema. Nada foi enviado.",
                                );
                            }
                            RUNNING_SALE => {
                                return refusal(
                                    "confirmation_running",
                                    "Este item ainda está sendo gravado. Aguarde e confira na tela.",
                                );
                            }
                            _ => {}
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
                        REJECTED | NOTED_REJECTED => "rejected",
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

fn retry(id: &str) -> Value {
    json!({ "operation_id": "fiscal_invoice_retry", "path_params": { "id": id }, "body": {} })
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
        assert_eq!(lines[1], ISSUED_TO);
        assert_eq!(lines[2], environment);
        let production = sale == PRODUCTION_SALE;
        assert_eq!(
            lines[3] == "Em produção, a nota só é emitida com a sua confirmação.",
            production
        );
        assert!(
            lines.contains(
                &"Item 1: Milho em grão: 30.000 kg a R$ 2,17/kg, R$ 65.000,00; CFOP 5101, NCM 10059010"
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
        let approval = format!(
            "Nota em produção: o membro precisa aprovar na tela do sistema antes de confirmar. Abra: {APPROVAL_URL}"
        );
        if production {
            assert_eq!(lines.last().unwrap(), &approval);
            assert_eq!(
                lines[lines.len() - 2],
                "Ao confirmar, a nota é enviada à SEFAZ."
            );
            assert_eq!(answer["approval"]["url"], APPROVAL_URL);
        } else {
            assert_eq!(
                lines.last().unwrap(),
                "Ao confirmar, a nota é enviada à SEFAZ."
            );
            assert!(answer.get("approval").is_none(), "{answer}");
        }
        let summary = &answer["apply"]["items"][0]["summary"];
        assert_eq!(summary[0], "Emitir nota fiscal");
        assert_eq!(summary[1], ISSUED_TO);
        assert_eq!(summary[2], environment);
        assert!(
            !summary.to_string().contains("Nota em produção"),
            "{summary}"
        );
        assert_eq!(
            ledger.lock().unwrap().previews.last().unwrap()[0]["summary"],
            *summary
        );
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
async fn a_buyer_with_several_branches_is_listed_and_the_person_is_asked_which_one() {
    let (server, ledger, _) = server("authorized").await;

    let (error, listed) = call(
        &server,
        "read",
        json!({ "operation_id": "fiscal_invoice_issue_recipients", "query": { "sale_id": SEVERAL_SALE } }),
    )
    .await;
    let (failed, answer) = preview(&server, json!([issue(SEVERAL_SALE)])).await;

    assert!(!error, "{listed}");
    assert_eq!(listed["data"], branches());
    assert!(!failed, "{answer}");
    assert_eq!(answer["apply"], Value::Null);
    let check = &answer["items"][0]["check"];
    assert_eq!(check["code"], "recipient_document_required");
    assert_eq!(check["message"], CHOOSE);
    assert!(
        check["hint"]
            .as_str()
            .unwrap()
            .contains("Nunca escolha por ele"),
        "{check}"
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn an_issue_preview_sends_and_shows_the_branch_and_the_plates() {
    let (server, _, asked) = server("authorized").await;
    let mut item = issue(SEVERAL_SALE);
    item["body"]["recipient_document_id"] = json!(BRANCH);
    item["body"]["vehicles"] = json!([{ "plate": "ABC1D23", "uf": "SP" }]);

    let (error, answer) = preview(&server, json!([item.clone()])).await;

    assert!(!error, "{answer}");
    let lines = lines(&answer);
    assert_eq!(
        lines[1],
        "Emitir nota fiscal da venda para João da Silva, Filial Sul (11222333000343)"
    );
    assert!(
        lines.contains(&"Placas: ABC1D23 (SP), DEF4G56 (falta a UF)".to_owned()),
        "{lines:?}"
    );
    assert_eq!(asked.lock().unwrap()[0], item["body"]);
    item["body"]["document_sha256"] = json!(HASH);
    assert_eq!(answer["apply"]["items"][0]["body"], item["body"]);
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
async fn a_second_note_is_confirmed_only_beside_the_warning_the_preview_shows() {
    let (server, _, asked) = server("authorized").await;

    let issued = "Ao confirmar, a nota é enviada à SEFAZ.";
    let resent = "Ao confirmar, a nota é reenviada à SEFAZ.";
    for (mut item, warned, last) in [
        (issue(SALE), false, issued),
        (issue(NOTED_SALE), true, issued),
        (retry(REJECTED), false, resent),
        (retry(NOTED_REJECTED), true, resent),
    ] {
        item["body"]["confirm_second_note"] = json!(true);

        let (error, answer) = preview(&server, json!([item])).await;

        assert!(!error, "{answer}");
        let lines = lines(&answer);
        assert_eq!(lines[lines.len() - 2] == SECOND_NOTE, warned, "{lines:?}");
        assert_eq!(lines.last().unwrap(), last);
        let body = &answer["apply"]["items"][0]["body"];
        assert_eq!(body["document_sha256"], HASH);
        assert_eq!(body["confirm_second_note"] == true, warned, "{body}");
    }
    let flags: Vec<Value> = asked
        .lock()
        .unwrap()
        .iter()
        .map(|body| body["confirm_second_note"].clone())
        .collect();
    let once = [Value::Null, Value::Null, json!(true)];
    assert_eq!(flags, [once.clone(), once].concat());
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
        "Os dados fiscais ainda dependem do contador. Por enquanto a nota não pode ser emitida; não há o que fazer pelo assistente."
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
    assert_eq!(
        lines[1],
        "Reenviar a nota 1-7 rejeitada, para João da Silva (52998224725)"
    );
    assert_eq!(
        lines.last().unwrap(),
        "Ao confirmar, a nota é reenviada à SEFAZ."
    );
    assert_eq!(
        answer["apply"]["items"][0]["path"],
        format!("/invoices/{REJECTED}/retry")
    );
    assert_eq!(
        answer["apply"]["items"][0]["body"],
        json!({ "document_sha256": HASH })
    );
    assert_eq!(
        answer["apply"]["items"][0]["summary"][0],
        "Reenviar nota fiscal rejeitada"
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
            "O cancelamento é enviado à SEFAZ e não pode ser desfeito.".to_owned(),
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
        (
            "authorized",
            "Nota autorizada pela SEFAZ. Nota 1-12, chave de acesso 41261011222333000181550010000000121000000012. Ambiente de homologação: nota de teste, sem valor fiscal.".to_owned(),
        ),
        (
            "processing",
            "Nota enviada. A SEFAZ ainda não respondeu; o sistema confere sozinho a cada 5 minutos. Consulte a nota em instantes.".to_owned(),
        ),
        (
            "rejected",
            "A SEFAZ rejeitou a nota: 539 · Duplicidade de NF-e. O número 12 continua reservado. Corrija o que a SEFAZ apontou e peça para reenviar a nota rejeitada.".to_owned(),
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
        let again = &again["items"][0];
        assert_eq!(again["status"], "done", "{again}");
        assert_eq!(again["message"], message, "{again}");
        assert_eq!(again["invoice"], item["invoice"], "{again}");
        assert_eq!(ledger.lock().unwrap().runs, 1, "a finished item runs nothing twice");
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
        "Não foi possível confirmar o resultado com a SEFAZ. A nota pode ter sido enviada. Consulte as notas da venda antes de gerar outra prévia."
    );
    assert_eq!(
        item["check"],
        json!({ "operation_id": "fiscal_invoice_list", "query": { "operation": "sale", "operation_id": BOOM_SALE } })
    );
}

#[tokio::test]
async fn an_issue_still_running_is_unconfirmed_and_never_a_failure() {
    let (server, _, _) = server("authorized").await;
    let apply = previewed_apply(&server, RUNNING_SALE).await;

    let (error, answer) = call(&server, "apply_confirmed", apply).await;

    assert!(!error, "{answer}");
    let item = &answer["items"][0];
    assert_eq!(item["status"], "unconfirmed");
    assert_eq!(item["check"]["operation_id"], "fiscal_invoice_list");
}

#[tokio::test]
async fn a_production_note_waits_for_the_screen_and_a_refused_one_stops() {
    let (server, ledger, _) = server("authorized").await;
    let apply = previewed_apply(&server, PRODUCTION_SALE).await;

    let (error, answer) = call(&server, "apply_confirmed", apply).await;

    assert!(!error, "{answer}");
    let item = &answer["items"][0];
    assert_eq!(item["status"], "waiting");
    assert_eq!(item["url"], APPROVAL_URL);
    assert_eq!(ledger.lock().unwrap().runs, 0);

    let apply = previewed_apply(&server, REFUSED_SALE).await;
    let (error, answer) = call(&server, "apply_confirmed", apply).await;
    assert!(error, "{answer}");
    assert_eq!(
        answer,
        "Você recusou esta confirmação na tela do sistema. Nada foi enviado."
    );
}

#[tokio::test]
async fn apply_echoes_the_previewed_summary_first_and_a_changed_one_is_refused() {
    let (server, _, _) = server("authorized").await;
    let apply = previewed_apply(&server, SALE).await;

    let mut arguments = apply.clone();
    arguments["company_id"] = json!(super::COMPANY);
    let body: Value = server
        .rpc(
            Some(FULL),
            "tools/call",
            json!({ "name": "apply_confirmed", "arguments": arguments }),
        )
        .await
        .json()
        .await
        .unwrap();
    let blocks = body["result"]["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 3, "{body}");
    let first = blocks[0]["text"].as_str().unwrap();
    assert!(
        first.starts_with(&format!("Emitir nota fiscal\n{ISSUED_TO}\n")),
        "{first}"
    );
    assert_eq!(blocks[1]["text"], "Empresa: Fazenda Boa");

    let mut changed = apply;
    changed["items"][0]["summary"][1] = json!("Emitir nota fiscal da venda para Outra Pessoa");
    let (error, answer) = call(&server, "apply_confirmed", changed).await;
    assert!(error, "{answer}");
    assert_eq!(
        answer,
        "O lote mudou depois da prévia. Gere uma nova prévia."
    );
}

#[tokio::test]
async fn an_unknown_environment_blocks_the_preview() {
    let (server, ledger, _) = server("authorized").await;

    let (error, answer) = preview(&server, json!([issue(ELSEWHERE_SALE)])).await;

    assert!(!error, "{answer}");
    assert_eq!(answer["apply"], Value::Null);
    assert_eq!(answer["items"][0]["check"]["code"], "environment_unknown");
    assert_eq!(
        answer["items"][0]["check"]["message"],
        "Não foi possível confirmar o ambiente da nota. Faça pela tela."
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn the_assistant_refuses_to_switch_the_fiscal_environment_to_production() {
    let (server, ledger, _) = server("authorized").await;

    let (error, answer) = preview(
        &server,
        json!([{ "operation_id": "fiscal_profile_set_environment", "body": { "environment": "production" } }]),
    )
    .await;

    assert!(error, "{answer}");
    assert_eq!(
        answer,
        "Item 0: O ambiente de produção só pode ser ativado na tela Perfil fiscal, pelo próprio usuário."
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[test]
fn the_cancel_and_retry_checks_use_the_read_tool_s_path_and_their_own_texts() {
    use crate::enrichers::{INVOICE_CANCEL, INVOICE_RETRY};
    let path = format!("/invoices/{AUTHORIZED}/cancel");
    let item =
        crate::writes::tests_support::unconfirmed(0, Some(INVOICE_CANCEL), &path, &Value::Null);
    assert_eq!(
        item["message"],
        "Não foi possível confirmar o cancelamento. Ele pode ter sido enviado. Consulte a nota antes de tentar de novo."
    );
    assert_eq!(
        item["check"],
        json!({ "operation_id": "fiscal_invoice_get", "path": { "id": AUTHORIZED } })
    );
    let path = format!("/invoices/{REJECTED}/retry");
    let item =
        crate::writes::tests_support::unconfirmed(0, Some(INVOICE_RETRY), &path, &Value::Null);
    assert_eq!(item["check"]["path"]["id"], REJECTED);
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

#[test]
fn the_summary_hash_matches_the_vector_shared_with_the_api() {
    let item = json!({
        "method": "POST", "path": "/invoices/issue", "body": {},
        "summary": ["Emitir nota fiscal", "Ambiente: produção. A nota tem valor fiscal."],
    });
    assert_eq!(
        crate::writes::batch_sha256(&[item]),
        "6b13b31dbe3b33fb28dfd18d5902cfd3de4de73b70595cc7ca295fe9d7bd980d"
    );
}
