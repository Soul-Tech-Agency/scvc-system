use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{EMPLOYEE, INCOMPLETE_PARTNER, TOKEN, WRITER, fake_api, server_with};
use crate::writes::{TITLES, WRITE_TOOLS, batch_sha256};

const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000010";
const GENERATED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000011";
const MANUAL: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const EMPLOYEE_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000013";
pub(super) const SALARY_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c1";
pub(super) const SALE_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c2";
pub(super) const UNDONE_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000c3";

const PARTLY_SAVED: &str = "O lote mudou depois da prévia e parte dele já foi gravada. Confira o que foi gravado e gere uma nova prévia só do que falta.";

#[derive(Default)]
pub(super) struct Ledger {
    pub(super) previews: Vec<Value>,
    answers: HashMap<usize, (StatusCode, Value)>,
    pub(super) runs: usize,
    refused: usize,
    pub(super) task_reads: usize,
    pub(super) request_reads: usize,
}

pub(super) type Shared = Arc<Mutex<Ledger>>;

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": code, "message": message } })),
    )
        .into_response()
}

pub(super) async fn write(
    ledger: Shared,
    headers: HeaderMap,
    method: &str,
    path: String,
    body: Value,
) -> Response {
    let header = headers
        .get("assistant-confirmation")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let mut parts = header.split("; ");
    let (Some("scc_test"), Some(item), Some(batch)) = (parts.next(), parts.next(), parts.next())
    else {
        return error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Você não tem permissão para isso.",
        );
    };
    let index: usize = item.trim_start_matches("item=").parse().unwrap();
    let mut ledger = ledger.lock().unwrap();
    let Some(items) = ledger.previews.last().cloned() else {
        return error(
            StatusCode::NOT_FOUND,
            "not_found",
            "Registro não encontrado.",
        );
    };
    let sent = json!({ "method": method, "path": path, "body": body });
    let mut previewed = items[index].clone();
    if let Some(item) = previewed.as_object_mut() {
        item.remove("summary");
    }
    if batch.trim_start_matches("batch=") != batch_sha256(items.as_array().unwrap())
        || previewed != sent
    {
        let partly_saved = ledger.answers.len() < items.as_array().unwrap().len()
            && ledger
                .answers
                .values()
                .any(|(status, _)| status.is_success());
        return error(
            StatusCode::CONFLICT,
            "confirmation_changed",
            if partly_saved {
                PARTLY_SAVED
            } else {
                "O lote mudou depois da prévia. Gere uma nova prévia."
            },
        );
    }
    if let Some((status, answer)) = ledger.answers.get(&index) {
        return (*status, Json(answer.clone())).into_response();
    }
    let refusal = match body["document"].as_str() {
        Some("expired") => Some((
            StatusCode::CONFLICT,
            "confirmation_expired",
            "A confirmação expirou. Gere uma nova prévia.",
        )),
        Some("running") => Some((
            StatusCode::CONFLICT,
            "confirmation_running",
            "Este item ainda está sendo gravado. Aguarde e confira na tela.",
        )),
        Some("unknown") => Some((
            StatusCode::NOT_FOUND,
            "confirmation_unknown",
            "Registro não encontrado.",
        )),
        _ => None,
    };
    if let Some((status, code, message)) = refusal {
        ledger.refused += 1;
        return error(status, code, message);
    }
    ledger.runs += 1;
    let (status, answer) = match body["document"].as_str() {
        Some("dup") => (
            StatusCode::CONFLICT,
            json!({ "error": { "code": "partner_document_in_use", "message": "Este documento já é de um parceiro da empresa." } }),
        ),
        Some("boom") => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        Some("empty") => return StatusCode::NO_CONTENT.into_response(),
        Some("unreadable") => return (StatusCode::CREATED, "<html>").into_response(),
        Some("forbidden") => {
            return error(
                StatusCode::FORBIDDEN,
                "forbidden",
                "Você não tem permissão para isso.",
            );
        }
        Some(limited) if limited.starts_with("limited") => {
            let mut response = error(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                "Muitas solicitações do assistente. Tente novamente em instantes.",
            );
            if let Some((_, seconds)) = limited.split_once(' ') {
                response
                    .headers_mut()
                    .insert("retry-after", seconds.parse().unwrap());
            }
            return response;
        }
        _ if body["description"] == "Com aviso" => (
            StatusCode::OK,
            json!({ "data": {
                "id": path.trim_start_matches("/titles/"), "description": "Com aviso",
                "warnings": [{
                    "code": "forgiven_moved_to_withheld_tax", "amount": 60_000,
                    "category_id": "0190a8a8-7b1c-7c3e-8f00-000000000077",
                    "category_name": "Impostos retidos",
                    "message": "Esta conta tem perdão do credor e agora está em Impostos retidos.",
                }],
            } }),
        ),
        _ if body.get("phones").is_some() => (
            StatusCode::OK,
            json!({ "data": {
                "id": PARTNER, "name": "Produtor", "phone": "+5514977776666",
                "phones": [
                    { "phone": "+5514977776666", "label": null, "is_main": true },
                    { "phone": "+551432221111", "label": "Casa da mãe", "is_main": false },
                ],
            } }),
        ),
        _ if body.get("person_kind").is_some() => (
            StatusCode::CREATED,
            json!({ "data": {
                "id": PARTNER, "name": body["name"], "document": null,
                "person_kind": body["person_kind"], "phone": null, "phones": [],
                "incomplete": true, "missing_fields": ["document", "phone"],
            } }),
        ),
        _ => (
            StatusCode::CREATED,
            json!({ "data": { "id": PARTNER, "name": body["name"] } }),
        ),
    };
    let summary = match answer["data"].get("id") {
        Some(id) => json!({ "data": { "id": id } }),
        None => answer.clone(),
    };
    ledger.answers.insert(index, (status, summary));
    (status, Json(answer)).into_response()
}

pub(super) fn write_api(resource: String, ledger: Shared) -> Router {
    let previews = ledger.clone();
    let creates = ledger.clone();
    let partner_updates = ledger.clone();
    let partner_edits = ledger.clone();
    let title_creates = ledger.clone();
    fake_api(resource)
        .route(
            "/assistant/confirmations",
            post(move |Json(body): Json<Value>| {
                let ledger = previews.clone();
                async move {
                    let items = body["items"].clone();
                    ledger.lock().unwrap().previews.push(items.clone());
                    let production = items.to_string().contains("Ambiente: produção");
                    (
                        StatusCode::CREATED,
                        Json(json!({ "data": {
                            "confirmation": "scc_test",
                            "expires_at": "2026-10-27T12:10:00Z",
                            "batch_sha256": batch_sha256(items.as_array().unwrap()),
                            "approval": if production {
                                json!({ "required": true, "url": "https://app.example.com/assistente/aprovar?c=0190a8a8-7b1c-7c3e-8f00-000000000099" })
                            } else {
                                Value::Null
                            },
                        } })),
                    )
                }
            }),
        )
        .route(
            "/partners",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                write(creates.clone(), headers, "POST", "/partners".to_owned(), body)
            }),
        )
        .route(
            "/partners/{id}",
            axum::routing::patch(
                move |headers: HeaderMap, Path(id): Path<String>, Json(body): Json<Value>| {
                    write(partner_edits.clone(), headers, "PATCH", format!("/partners/{id}"), body)
                },
            ),
        )
        .route(
            "/titles/{id}",
            get(|Path(id): Path<String>| async move {
                let origin = match id.as_str() {
                    GENERATED | UNDONE_TITLE => "purchase",
                    SALARY_TITLE => "employee_payment",
                    SALE_TITLE => "sale",
                    _ => "manual",
                };
                let partner = if id == EMPLOYEE_TITLE { json!(EMPLOYEE) } else if id == QA_NOPAYEE { Value::Null } else { json!(PARTNER) };
                Json(json!({ "data": {
                    "id": id, "origin": origin, "version": 3, "description": "Energia",
                    "origin_status": (id == UNDONE_TITLE).then_some("reverted"),
                    "partner_id": partner, "partner_name": if id == QA_NOPAYEE { Value::Null } else { json!("Produtor") },
                    "installments": [{ "number": 1, "due_on": "2026-11-10", "amount": 1000, "open": 1000 }],
                } }))
            })
            .patch(move |headers: HeaderMap, Path(id): Path<String>, Json(body): Json<Value>| {
                write(partner_updates.clone(), headers, "PATCH", format!("/titles/{id}"), body)
            }),
        )
        .route(
            "/titles",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                write(title_creates.clone(), headers, "POST", "/titles".to_owned(), body)
            }),
        )
}

async fn writer() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = ledger.clone();
    let server = server_with(move |resource| write_api(resource, shared)).await;
    (server, ledger)
}

fn partner(name: &str, document: &str) -> Value {
    json!({ "action": "create", "body": {
        "name": name, "document": document, "phone": "(14) 98888-7777", "types": ["producer"],
    } })
}

pub(super) async fn preview(server: &super::Server, tool: &str, items: Value) -> (bool, Value) {
    let (is_error, text) = server
        .call_as(WRITER, tool, json!({ "items": items }))
        .await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

async fn apply(server: &super::Server, apply: &Value) -> (bool, Value) {
    let (is_error, text) = server
        .call_as(WRITER, "apply_confirmed", apply.clone())
        .await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

#[tokio::test]
async fn a_writer_connection_lists_the_previews_and_apply_confirmed() {
    let (server, _) = writer().await;
    let body: Value = server
        .rpc(Some(WRITER), "tools/list", json!({}))
        .await
        .json()
        .await
        .unwrap();
    let tools = body["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "whoami",
            "list_companies",
            "list_read_operations",
            "read",
            "list_operations",
            "describe_operation",
            "preview_write",
            "party_preview_partners",
            "finance_preview_titles",
            "apply_confirmed"
        ]
    );
    let apply = &tools[9]["annotations"];
    assert_eq!(apply["readOnlyHint"], false);
    assert_eq!(apply["destructiveHint"], true);
    assert_eq!(apply["idempotentHint"], true);
    assert!(
        tools[4..6]
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == true)
    );
    assert!(!tools[4].to_string().contains("$ref"));
}

#[tokio::test]
async fn a_read_only_connection_cannot_preview_or_apply() {
    let (server, ledger) = writer().await;
    for tool in ["party_preview_partners", "apply_confirmed"] {
        let response = server
            .rpc(
                Some(TOKEN),
                "tools/call",
                json!({ "name": tool, "arguments": { "items": [partner("Ana", "1")] } }),
            )
            .await;
        let body: Value = response.json().await.unwrap();
        assert!(body["error"].is_object(), "{body}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn the_preview_writes_nothing_and_shows_each_item_as_it_will_be_saved() {
    let (server, ledger) = writer().await;

    let (is_error, shown) = preview(
        &server,
        "party_preview_partners",
        json!([partner("Ana", "52998224725")]),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert_eq!(shown["items"][0]["action"], "create");
    assert_eq!(shown["items"][0]["after"]["name"], "Ana");
    assert_eq!(shown["apply"]["confirmation"], "scc_test");
    assert_eq!(
        shown["apply"]["items"][0],
        json!({ "method": "POST", "path": "/partners", "body": partner("Ana", "52998224725")["body"] })
    );
    let ledger = ledger.lock().unwrap();
    assert_eq!(ledger.previews.len(), 1);
    assert_eq!(ledger.runs, 0);
}

#[tokio::test]
async fn each_item_answers_on_its_own_and_a_repeat_replays_without_running_again() {
    let (server, ledger) = writer().await;
    let (_, shown) = preview(
        &server,
        "party_preview_partners",
        json!([
            partner("Ana", "1"),
            partner("Bia", "dup"),
            partner("Caio", "boom")
        ]),
    )
    .await;

    let (is_error, first) = apply(&server, &shown["apply"]).await;

    assert!(!is_error, "{first}");
    assert_eq!(first["items"][0]["status"], "done");
    assert_eq!(first["items"][0]["data"]["name"], "Ana");
    assert_eq!(first["items"][1]["status"], "failed");
    assert_eq!(first["items"][1]["code"], "partner_document_in_use");
    assert_eq!(first["items"][2]["status"], "unconfirmed");
    assert_eq!(
        first["items"][2]["message"],
        "Não confirmado; confira na tela."
    );
    let runs = ledger.lock().unwrap().runs;

    let (_, second) = apply(&server, &shown["apply"]).await;

    assert_eq!(second["items"][0]["status"], "done");
    assert_eq!(second["items"][0]["data"], json!({ "id": PARTNER }));
    assert_eq!(second["items"][1], first["items"][1]);
    assert_eq!(ledger.lock().unwrap().runs, runs + 1);
}

async fn previewed_documents(server: &super::Server, documents: &[&str]) -> Value {
    let items: Vec<Value> = documents
        .iter()
        .map(|document| partner("Ana", document))
        .collect();
    let (is_error, shown) = preview(server, "party_preview_partners", json!(items)).await;
    assert!(!is_error, "{shown}");
    shown["apply"].clone()
}

#[tokio::test]
async fn a_one_item_batch_sent_again_answers_what_it_wrote() {
    let (server, ledger) = writer().await;
    let batch = previewed_documents(&server, &["1"]).await;
    let (_, first) = apply(&server, &batch).await;
    assert_eq!(first["items"][0]["status"], "done", "{first}");

    let (is_error, again) = apply(&server, &batch).await;

    assert!(!is_error, "{again}");
    assert_eq!(
        again["items"][0],
        json!({ "index": 0, "status": "done", "data": { "id": PARTNER } })
    );
    assert_eq!(ledger.lock().unwrap().runs, 1);
}

#[tokio::test]
async fn a_batch_sent_again_after_the_expiry_tells_done_unconfirmed_and_expired_apart() {
    let (server, ledger) = writer().await;
    let batch = previewed_documents(&server, &["1", "running", "expired"]).await;
    apply(&server, &batch).await;
    let runs = ledger.lock().unwrap().runs;

    let (is_error, again) = apply(&server, &batch).await;

    assert!(!is_error, "{again}");
    assert_eq!(again["items"][0]["status"], "done", "{again}");
    assert_eq!(again["items"][1]["status"], "unconfirmed", "{again}");
    assert_eq!(
        again["items"][1]["message"],
        "Não confirmado; confira na tela."
    );
    assert_eq!(again["items"][2]["status"], "failed", "{again}");
    assert_eq!(again["items"][2]["code"], "confirmation_expired");
    assert_eq!(ledger.lock().unwrap().runs, runs);
}

#[tokio::test]
async fn an_expired_item_does_not_hide_a_later_one_already_written() {
    let (server, _) = writer().await;
    let batch = previewed_documents(&server, &["expired", "1"]).await;

    let (is_error, answer) = apply(&server, &batch).await;

    assert!(!is_error, "{answer}");
    assert_eq!(answer["items"][0]["code"], "confirmation_expired");
    assert_eq!(answer["items"][1]["status"], "done", "{answer}");

    let (server, _) = writer().await;
    let batch = previewed_documents(&server, &["expired", "expired"]).await;
    let (is_error, answer) = apply(&server, &batch).await;
    assert!(is_error, "{answer}");
    assert_eq!(answer, "A confirmação expirou. Gere uma nova prévia.");
}

#[tokio::test]
async fn an_unknown_confirmation_leaves_every_item_unconfirmed_after_one_call() {
    let (server, ledger) = writer().await;
    let batch = previewed_documents(&server, &["unknown", "1", "2"]).await;

    let (is_error, answer) = apply(&server, &batch).await;

    assert!(!is_error, "{answer}");
    for index in 0..3 {
        assert_eq!(
            answer["items"][index],
            json!({
                "index": index, "status": "unconfirmed",
                "message": "Não confirmado; confira na tela.",
            })
        );
    }
    let ledger = ledger.lock().unwrap();
    assert_eq!((ledger.refused, ledger.runs), (1, 0));
}

#[tokio::test]
async fn a_write_answered_without_a_body_is_done_and_the_batch_goes_on() {
    let (server, _) = writer().await;
    let batch = previewed_documents(&server, &["empty", "1"]).await;

    let (is_error, answer) = apply(&server, &batch).await;

    assert!(!is_error, "{answer}");
    assert_eq!(
        answer["items"][0],
        json!({ "index": 0, "status": "done", "data": null })
    );
    assert_eq!(answer["items"][1]["status"], "done", "{answer}");
}

#[tokio::test]
async fn a_write_answered_with_an_unreadable_body_is_unconfirmed_and_the_batch_goes_on() {
    let (server, _) = writer().await;
    let batch = previewed_documents(&server, &["unreadable", "1"]).await;

    let (is_error, answer) = apply(&server, &batch).await;

    assert!(!is_error, "{answer}");
    assert_eq!(
        answer["items"][0],
        json!({
            "index": 0, "status": "unconfirmed",
            "message": "Não confirmado; confira na tela.",
        })
    );
    assert_eq!(answer["items"][1]["status"], "done", "{answer}");
}

#[tokio::test]
async fn a_forbidden_item_says_to_check_the_screen_when_it_was_sent_before() {
    let (server, _) = writer().await;
    let batch = previewed_documents(&server, &["forbidden"]).await;

    let (is_error, answer) = apply(&server, &batch).await;

    assert!(!is_error, "{answer}");
    assert_eq!(
        answer["items"][0],
        json!({
            "index": 0, "status": "failed", "code": "forbidden",
            "message": "Você não tem permissão para isso. Se este item já tinha sido enviado, confira na tela.",
        })
    );
}

fn limited(wait: &str) -> String {
    format!(
        "Muitas solicitações do assistente. Espere {wait} e envie de novo o lote inteiro, sem mudar nada, com a mesma confirmação, mesmo que ela tenha expirado. O que já foi gravado não se repete. Gere uma nova prévia só dos itens que responderem que a confirmação expirou."
    )
}

#[tokio::test]
async fn an_item_the_api_s_limit_refuses_leaves_the_rest_of_the_batch_unconfirmed() {
    for (document, wait) in [
        ("limited", "alguns minutos"),
        ("limited soon", "alguns minutos"),
        ("limited 60", "1 minuto"),
        ("limited 600", "10 minutos"),
        ("limited 3600", "1 hora"),
    ] {
        let (server, ledger) = writer().await;
        let batch = previewed_documents(&server, &["1", document, "2"]).await;

        let (is_error, answer) = apply(&server, &batch).await;

        assert!(!is_error, "{answer}");
        assert_eq!(answer["items"][0]["status"], "done", "{answer}");
        for index in [1, 2] {
            assert_eq!(
                answer["items"][index],
                json!({ "index": index, "status": "unconfirmed", "message": limited(wait) })
            );
        }
        assert_eq!(ledger.lock().unwrap().runs, 2);
    }
}

#[tokio::test]
async fn a_full_batch_sent_again_above_the_hourly_limit_leaves_what_it_stopped_unconfirmed() {
    let (server, ledger) = writer().await;
    let documents: Vec<String> = (0..80).map(|index| index.to_string()).collect();
    let documents: Vec<&str> = documents.iter().map(String::as_str).collect();
    let batch = previewed_documents(&server, &documents).await;
    for _ in 0..3 {
        let (is_error, answer) = apply(&server, &batch).await;
        assert!(!is_error, "{answer}");
    }

    let (is_error, answer) = apply(&server, &batch).await;

    assert!(!is_error, "{answer}");
    let items = answer["items"].as_array().unwrap();
    assert_eq!(items.len(), 80);
    assert!(items[..60].iter().all(|item| item["status"] == "done"));
    for (index, item) in items.iter().enumerate().skip(60) {
        assert_eq!(
            *item,
            json!({ "index": index, "status": "unconfirmed", "message": limited("1 hora") })
        );
    }
    assert_eq!(ledger.lock().unwrap().runs, 80);
}

#[tokio::test]
async fn a_partner_update_preview_shows_the_current_phones_without_their_labels() {
    let (server, _) = writer().await;

    let (is_error, shown) = preview(
        &server,
        "party_preview_partners",
        json!([{ "action": "update", "id": PARTNER, "body": {
            "phone": "(14) 97777-6666",
            "phones": [{ "phone": "(14) 97777-6666", "is_main": true }],
        } }]),
    )
    .await;

    assert!(!is_error, "{shown}");
    let before = &shown["items"][0]["before"];
    assert_eq!(before["phone"], "+5514988887777");
    assert_eq!(
        before["phones"],
        json!([
            { "phone": "+5514988887777", "is_main": true },
            { "phone": "+551432221111", "is_main": false },
        ])
    );
    let text = shown.to_string();
    assert!(!text.contains("Celular do João"), "{text}");
    assert!(!text.contains("Casa da mãe"), "{text}");
    assert!(
        shown["items"][0]["lines"]
            .as_array()
            .unwrap()
            .contains(&json!(
                "Os rótulos dos telefones que continuam na lista são mantidos."
            )),
        "{shown}"
    );
    let sent = &shown["apply"]["items"][0]["body"]["phones"][0];
    assert!(sent.get("label").is_none(), "{sent}");
}

#[tokio::test]
async fn an_update_without_phones_has_no_label_line() {
    let (server, _) = writer().await;

    let (is_error, shown) = preview(
        &server,
        "party_preview_partners",
        json!([{ "action": "update", "id": PARTNER, "body": { "name": "Outro" } }]),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert!(
        !shown.to_string().contains("Os rótulos dos telefones"),
        "{shown}"
    );
}

#[tokio::test]
async fn apply_confirmed_answers_the_phones_without_their_labels() {
    let (server, _) = writer().await;
    let (_, shown) = preview(
        &server,
        "party_preview_partners",
        json!([{ "action": "update", "id": PARTNER, "body": {
            "phones": [
                { "phone": "(14) 97777-6666", "is_main": true },
                { "phone": "(14) 3222-1111", "is_main": false },
            ],
        } }]),
    )
    .await;

    let (is_error, applied) = apply(&server, &shown["apply"]).await;

    assert!(!is_error, "{applied}");
    assert_eq!(applied["items"][0]["status"], "done", "{applied}");
    assert_eq!(
        applied["items"][0]["data"]["phones"],
        json!([
            { "phone": "+5514977776666", "is_main": true },
            { "phone": "+551432221111", "is_main": false },
        ])
    );
    assert!(!applied.to_string().contains("Casa da mãe"), "{applied}");
}

#[tokio::test]
async fn a_batch_changed_after_the_preview_writes_nothing() {
    let (server, ledger) = writer().await;
    let (_, shown) = preview(
        &server,
        "party_preview_partners",
        json!([partner("Ana", "1"), partner("Bia", "2")]),
    )
    .await;
    let mut changed = shown["apply"].clone();
    changed["items"][1]["body"]["name"] = json!("Bianca");

    let (is_error, text) = apply(&server, &changed).await;

    assert!(is_error);
    assert_eq!(text, "O lote mudou depois da prévia. Gere uma nova prévia.");
    assert_eq!(ledger.lock().unwrap().runs, 0);
}

#[tokio::test]
async fn a_batch_changed_after_part_of_it_was_saved_says_so_and_writes_nothing_more() {
    let (server, ledger) = writer().await;
    let (_, shown) = preview(
        &server,
        "party_preview_partners",
        json!([
            partner("Ana", "1"),
            partner("Bia", "running"),
            partner("Carla", "3")
        ]),
    )
    .await;
    let (is_error, applied) = apply(&server, &shown["apply"]).await;
    assert!(!is_error, "{applied}");
    assert_eq!(applied["items"][0]["status"], "done", "{applied}");
    let runs = ledger.lock().unwrap().runs;

    for index in 0..3 {
        let mut changed = shown["apply"].clone();
        changed["items"][index]["body"]["name"] = json!("Outro nome");

        let (is_error, text) = apply(&server, &changed).await;

        assert!(is_error, "{index}");
        assert_eq!(text, PARTLY_SAVED, "{index}");
    }
    assert_eq!(ledger.lock().unwrap().runs, runs);
}

#[tokio::test]
async fn apply_confirmed_sends_only_the_scope_s_writes() {
    let (server, ledger) = writer().await;
    let (_, shown) = preview(
        &server,
        "party_preview_partners",
        json!([partner("Ana", "1")]),
    )
    .await;
    let id = Uuid::now_v7();

    for (method, path) in [
        ("DELETE", format!("/partners/{id}")),
        ("PUT", format!("/partners/{id}")),
        ("POST", "/members".to_owned()),
        ("PATCH", format!("/partners/{id}/payment-accounts")),
        ("PATCH", "/partners/x".to_owned()),
        ("POST", "/partners?x=1".to_owned()),
    ] {
        let mut changed = shown["apply"].clone();
        changed["items"][0]["method"] = json!(method);
        changed["items"][0]["path"] = json!(path);

        let (is_error, text) = apply(&server, &changed).await;

        assert!(is_error, "{method} {path}");
        assert_eq!(
            text, "O lote mudou depois da prévia. Gere uma nova prévia.",
            "{method} {path}"
        );
    }
    assert_eq!(ledger.lock().unwrap().runs, 0);
}

#[tokio::test]
async fn employees_are_never_registered_edited_or_billed() {
    let (server, ledger) = writer().await;
    let mut employee = partner("Zé", "1");
    employee["body"]["types"] = json!(["producer", "employee"]);
    let cases = [
        ("party_preview_partners", json!([employee])),
        (
            "party_preview_partners",
            json!([{ "action": "update", "id": EMPLOYEE, "body": { "phone": "(14) 1" } }]),
        ),
        (
            "finance_preview_titles",
            json!([{ "action": "create", "body": {
                "kind": "payable", "partner_id": EMPLOYEE, "description": "Salário",
                "category_id": PARTNER, "installments": [{ "due_on": "2026-11-05", "amount": 100 }],
            } }]),
        ),
    ];
    for (tool, items) in cases {
        let (is_error, text) = preview(&server, tool, items).await;
        assert!(is_error, "{text}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn an_edit_shows_before_and_after_and_binds_the_version_it_read() {
    let (server, _) = writer().await;
    let body = json!({ "description": "Energia de março" });

    let (is_error, shown) = preview(
        &server,
        "finance_preview_titles",
        json!([{ "action": "update", "id": MANUAL, "body": body }]),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert_eq!(
        shown["items"][0]["before"],
        json!({ "description": "Energia" })
    );
    assert_eq!(
        shown["items"][0]["after"]["description"],
        "Energia de março"
    );
    assert_eq!(
        shown["apply"]["items"][0],
        json!({
            "method": "PATCH",
            "path": format!("/titles/{MANUAL}"),
            "body": { "description": "Energia de março", "version": 3 },
        })
    );
}

#[tokio::test]
async fn a_title_generated_by_an_operation_is_not_edited() {
    let (server, ledger) = writer().await;
    let (is_error, text) = preview(
        &server,
        "finance_preview_titles",
        json!([{ "action": "update", "id": GENERATED, "body": { "description": "x" } }]),
    )
    .await;
    assert!(is_error);
    assert!(text.as_str().unwrap().contains("lançadas à mão"), "{text}");
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_title_of_an_employee_is_not_edited() {
    let (server, ledger) = writer().await;
    let (is_error, text) = preview(
        &server,
        "finance_preview_titles",
        json!([{ "action": "update", "id": EMPLOYEE_TITLE, "body": { "description": "x" } }]),
    )
    .await;
    assert!(is_error, "{text}");
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_preview_over_one_hundred_items_is_refused_whole() {
    let (server, ledger) = writer().await;
    let items: Vec<Value> = (0..101).map(|i| partner("Ana", &i.to_string())).collect();
    let (is_error, text) = preview(&server, "party_preview_partners", json!(items)).await;
    assert!(is_error);
    assert_eq!(
        text,
        "Muitas solicitações do assistente em Fazenda Boa. Tente novamente em instantes."
    );
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[test]
fn every_write_tool_matches_its_openapi_operation() {
    let doc = super::openapi();
    let expected = [
        (
            "party_partner_register",
            "post",
            "/partners",
            "RegisterPartnerBody",
        ),
        (
            "party_partner_update",
            "patch",
            "/partners/{id}",
            "UpdatePartnerBody",
        ),
        (
            "finance_title_register",
            "post",
            "/titles",
            "RegisterTitleBody",
        ),
        (
            "finance_title_update",
            "patch",
            "/titles/{id}",
            "UpdateTitleBody",
        ),
    ];
    for (id, method, path, schema) in expected {
        let operation = &doc["paths"][path][method];
        assert_eq!(operation["operationId"], id);
        assert_eq!(
            operation["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{schema}")
        );
    }
    for tool in WRITE_TOOLS {
        let schema = tool.input_schema().to_string();
        assert!(
            !schema.contains("$ref") && schema.contains("\"body\":{"),
            "{}",
            tool.name
        );
    }
    assert!(TITLES.input_schema()["properties"]["items"]["items"]["oneOf"][0]["properties"]["body"]["required"]
        .as_array()
        .unwrap()
        .contains(&json!("installments")));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn the_batch_hash_is_the_api_test_vector() {
    let item = json!({ "method": "post", "path": "/partners", "body": { "types": ["producer"], "name": "Ana" } });
    let item_hash = hex(&Sha256::digest(
        br#"{"body":{"name":"Ana","types":["producer"]},"method":"POST","path":"/partners"}"#,
    ));
    assert_eq!(
        batch_sha256(&[item]),
        hex(&Sha256::digest(format!(r#"["{item_hash}"]"#).as_bytes()))
    );
}

#[test]
fn the_batch_hash_matches_the_vector_shared_with_the_api() {
    let items = [
        json!({
            "method": "patch",
            "path": "/titles/0190a8a8-7b1c-7c3e-8f00-000000000012?x=1&y=%C3%A9",
            "body": {
                "version": 3,
                "installments": [
                    { "amount": 12345, "due_on": "2026-11-05" },
                    { "amount": -1, "due_on": "2026-12-05" }
                ],
                "category_id": null,
                "description": "Açúcar \"especial\" \\ 50%",
                "partner_id": "0190a8a8-7b1c-7c3e-8f00-000000000010",
                "kind": "payable"
            }
        }),
        json!({ "method": "POST", "path": "/partners", "body": null }),
    ];

    assert_eq!(
        batch_sha256(&items),
        "e60964a6f41219150fbdef212b9bc3cae95d28397f588ae7b164f09504b3a645"
    );
}

#[tokio::test]
async fn qa_partner_previews_without_a_phone_are_accepted() {
    let (server, _ledger) = writer().await;
    let cases = [
        json!({ "action": "create", "body": { "name": "Sem", "document": "52998224725", "types": ["producer"] } }),
        json!({ "action": "create", "body": { "name": "Vazio", "document": "12345678909", "types": ["producer"], "phones": [] } }),
        json!({ "action": "create", "body": { "name": "Nulo", "document": "39053344705", "types": ["producer"], "phone": null } }),
        json!({ "action": "create", "body": { "name": "Com", "document": "39053344705", "types": ["producer"], "phones": [{"phone":"(14) 98888-7777","is_main":true}] } }),
        json!({ "action": "create", "body": { "name": "Com1", "document": "39053344705", "types": ["producer"], "phone": "(14) 98888-7777" } }),
        json!({ "action": "create", "body": { "name": "X", "types": ["producer"] } }),
        json!({ "action": "update", "id": PARTNER, "body": { "phones": [] } }),
        json!({ "action": "update", "id": PARTNER, "body": { "phone": "(14) 98888-7777" } }),
        json!({ "action": "update", "id": PARTNER, "body": { "name": "Y" } }),
    ];
    for c in cases {
        let (e, s) = preview(&server, "party_preview_partners", json!([c.clone()])).await;
        assert!(!e, "{c} => {s}");
    }
}

const QA_NOPAYEE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a1";

#[tokio::test]
async fn qa73_read_get_of_a_payee_less_title_says_sem_favorecido() {
    let (server, _) = writer().await;
    let (is_error, text) = server
        .call_as(WRITER, "read", json!({ "operation_id": "finance_title_get", "company_id": super::COMPANY, "path": { "id": QA_NOPAYEE } }))
        .await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    println!("get: {body}");
    assert!(body["data"]["partner_id"].is_null());
    assert_eq!(body["data"]["partner_name"], "Sem favorecido");
}

#[tokio::test]
async fn qa73_update_preview_sets_clears_and_creates_without_payee() {
    let (server, ledger) = writer().await;
    // set payee on a payee-less title
    let (is_error, shown) = preview(
        &server,
        "finance_preview_titles",
        json!([{ "action": "update", "id": QA_NOPAYEE, "body": { "partner_id": PARTNER } }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    println!("set: {shown}");
    assert!(shown["items"][0]["before"]["partner_id"].is_null());
    assert_eq!(shown["items"][0]["after"]["partner_id"], PARTNER);
    // clear the payee of a manual title
    let (is_error, shown) = preview(
        &server,
        "finance_preview_titles",
        json!([{ "action": "update", "id": MANUAL, "body": { "partner_id": null } }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    println!("clear: {shown}");
    assert_eq!(shown["items"][0]["before"]["partner_id"], PARTNER);
    assert!(shown["items"][0]["after"]["partner_id"].is_null());
    assert_eq!(
        shown["apply"]["items"][0]["body"]["partner_id"],
        Value::Null
    );
    // clear on a payee-less title (before and after both null)
    let (is_error, shown) = preview(
        &server,
        "finance_preview_titles",
        json!([{ "action": "update", "id": QA_NOPAYEE, "body": { "partner_id": null } }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    // create without a payee
    let (is_error, shown) = preview(
        &server,
        "finance_preview_titles",
        json!([{ "action": "create", "body": { "kind": "payable", "description": "x", "category_id": PARTNER, "installments": [{ "due_on": "2026-11-10", "amount": 100 }] } }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    assert_eq!(ledger.lock().unwrap().previews.len(), 4);
}

#[tokio::test]
async fn b5_the_partner_preview_tells_an_incomplete_partner_and_the_result_returns_its_flags() {
    let (server, _) = writer().await;
    let item = json!({ "action": "create", "body": {
        "name": "Ana", "person_kind": "individual", "types": ["producer"],
    } });

    let (is_error, shown) = preview(&server, "party_preview_partners", json!([item])).await;

    assert!(!is_error, "{shown}");
    assert_eq!(
        shown["items"][0]["lines"],
        json!([
            "Empresa: Fazenda Boa",
            "Cadastro incompleto: faltam CPF/CNPJ e telefone."
        ])
    );
    let (is_error, done) = apply(&server, &shown["apply"]).await;
    assert!(!is_error, "{done}");
    let data = &done["items"][0]["data"];
    assert_eq!(done["items"][0]["status"], "done");
    assert_eq!(data["person_kind"], "individual");
    assert_eq!(data["incomplete"], true);
    assert_eq!(data["missing_fields"], json!(["document", "phone"]));
    assert!(data["document"].is_null(), "{data}");
}

#[tokio::test]
async fn b5_a_complete_partner_preview_has_no_incomplete_line() {
    let (server, _) = writer().await;

    let (is_error, shown) = preview(
        &server,
        "party_preview_partners",
        json!([partner("Ana", "52998224725")]),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert!(
        !shown.to_string().contains("Cadastro incompleto"),
        "{shown}"
    );
}

#[test]
fn b5_the_partner_tool_says_document_and_phone_may_be_blank_and_asks_for_the_person_kind() {
    let description = crate::writes::PARTNERS.description;
    assert!(
        description.contains("CPF/CNPJ e telefone podem ficar em branco"),
        "{description}"
    );
    assert!(description.contains("cadastro"), "{description}");
    assert!(description.contains("incompleto"), "{description}");
    assert!(description.contains("person_kind"), "{description}");
    assert!(
        description.contains("pessoa física ou jurídica"),
        "{description}"
    );
}

#[tokio::test]
async fn b5_a_partner_update_preview_starts_from_the_record_and_keeps_the_phone_note() {
    let (server, _) = writer().await;

    let (is_error, shown) = preview(
        &server,
        "party_preview_partners",
        json!([
            { "action": "update", "id": INCOMPLETE_PARTNER, "body": { "phones": [] } },
            { "action": "update", "id": INCOMPLETE_PARTNER, "body": { "phone": "" } },
            { "action": "update", "id": INCOMPLETE_PARTNER, "body": { "document": "52998224725" } },
        ]),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert_eq!(
        shown["items"][0]["lines"],
        json!([
            "Empresa: Fazenda Boa",
            "Os rótulos dos telefones que continuam na lista são mantidos.",
            "Cadastro incompleto: faltam CPF/CNPJ e telefone."
        ])
    );
    assert_eq!(
        shown["items"][1]["lines"],
        json!([
            "Empresa: Fazenda Boa",
            "Cadastro incompleto: faltam CPF/CNPJ e telefone."
        ])
    );
    assert!(
        !shown["items"][2]
            .to_string()
            .contains("Cadastro incompleto"),
        "{shown}"
    );
}
