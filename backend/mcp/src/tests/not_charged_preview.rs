//! #140 N1-M (ADR 0042 amendment A15.1, A12.4): the "Não cobrar" preview is a POST read offered
//! through `read` only to a company consented `full`; it is never applied by the assistant and its
//! `preview_token` is `null` end to end. The API is faked.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::{
    BOTH, COMPANY, COMPANY_B, EMPLOYEE, FULL, MULTI, TOKEN, WRITER, authorized, fake_api,
    fake_api_with, server_with,
};

const ID: &str = "finance_title_not_charged_preview";
const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000140";

type Calls = Arc<Mutex<Vec<(Option<String>, Value)>>>;

const PAYROLL_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000150";
const EMPLOYEE_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000151";
const NAMED_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000152";
const PRODUCER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000153";

fn partner(title: &str) -> (&'static str, &'static str) {
    match title {
        EMPLOYEE_TITLE => (EMPLOYEE, "Produtor"),
        NAMED_TITLE => (PRODUCER, "Funcionário"),
        _ => (PRODUCER, "Produtor"),
    }
}

async fn server() -> (super::Server, Calls) {
    server_with_payroll(None).await
}

async fn server_with_payroll(payroll: Option<&'static str>) -> (super::Server, Calls) {
    let calls: Calls = Arc::default();
    let recorded = calls.clone();
    let server = server_with(move |resource| {
        Router::new()
            .route(
                "/titles/{id}/not-charged/preview",
                post(
                    move |Path(id): Path<String>, headers: HeaderMap, Json(body): Json<Value>| {
                        let recorded = recorded.clone();
                        async move {
                            let company = headers
                                .get("x-company-id")
                                .and_then(|value| value.to_str().ok())
                                .map(str::to_owned);
                            recorded.lock().unwrap().push((company.clone(), body.clone()));
                            if company.as_deref() == Some(COMPANY_B) {
                                return (
                                    StatusCode::FORBIDDEN,
                                    Json(json!({ "error": { "code": "forbidden", "message": "Só o dono da empresa pode fazer isso." } })),
                                )
                                    .into_response();
                            }
                            let (partner_id, partner_name) = partner(&id);
                            Json(json!({ "data": {
                                "title": {
                                    "id": id, "number": 42, "kind": "receivable",
                                    "partner_id": partner_id, "partner_name": partner_name,
                                },
                                "purpose": "not_charged",
                                "amount": body["amount"],
                                "open_after": 0,
                                "installments": [{ "number": 1, "amount": body["amount"] }],
                                "settled_on": body["settled_on"],
                                "reason": body["reason"],
                                "commission": { "present": false },
                                "preview_token": "0190a8a8-7b1c-7c3e-8f00-000000000141.c2VjcmV0c2VjcmV0c2VjcmV0",
                            } }))
                            .into_response()
                        }
                    },
                ),
            )
            .fallback_service(match payroll {
                None => fake_api(resource),
                Some(id) => fake_api_with(
                    resource,
                    get(move |headers: HeaderMap| async move {
                        if !authorized(&headers) {
                            return StatusCode::UNAUTHORIZED.into_response();
                        }
                        Json(json!({ "data": [
                            { "id": EMPLOYEE, "name": "Funcionário", "document": "11144477735" },
                        ], "payroll_record_ids": [id], "payroll_category_ids": [] }))
                        .into_response()
                    }),
                ),
            })
    })
    .await;
    (server, calls)
}

fn body() -> Value {
    json!({
        "amount": 120_000,
        "settled_on": "2026-12-14",
        "reason": "Combinado com o dono: este serviço não será cobrado.",
        "version": 7,
    })
}

fn arguments(company: &str) -> Value {
    json!({
        "company_id": company,
        "operation_id": ID,
        "path": { "id": TITLE },
        "body": body(),
    })
}

async fn read(server: &super::Server, token: &str, arguments: Value) -> (bool, Value) {
    let (error, text) = server.call_as(token, "read", arguments).await;
    (
        error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

async fn listed(server: &super::Server, token: &str, company: &str) -> Option<Value> {
    let (error, text) = server
        .call_as(
            token,
            "list_read_operations",
            json!({ "company_id": company }),
        )
        .await;
    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    answer["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|operation| operation["operation_id"] == ID)
        .cloned()
}

#[tokio::test]
async fn a_full_company_gets_the_preview_with_a_null_token() {
    let (server, calls) = server().await;

    let (error, answer) = read(&server, FULL, arguments(COMPANY)).await;

    assert!(!error, "{answer}");
    assert!(answer["data"].get("preview_token").is_some(), "{answer}");
    assert!(answer["data"]["preview_token"].is_null(), "{answer}");
    assert!(!answer.to_string().contains("c2VjcmV0"), "{answer}");
    assert_eq!(answer["data"]["amount"], 120_000);
    assert_eq!(
        *calls.lock().unwrap(),
        vec![(Some(COMPANY.to_owned()), body())]
    );
}

#[tokio::test]
async fn the_preview_answer_never_carries_employee_data() {
    let (server, calls) = server().await;
    for title in [EMPLOYEE_TITLE, NAMED_TITLE] {
        let mut arguments = arguments(COMPANY);
        arguments["path"]["id"] = json!(title);

        let (error, answer) = read(&server, FULL, arguments).await;

        assert!(error, "{title} {answer}");
        assert_eq!(answer, json!(crate::privacy::UNAVAILABLE), "{title}");
    }
    assert_eq!(calls.lock().unwrap().len(), 2);
    let (error, answer) = read(&server, FULL, arguments(COMPANY)).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["data"]["title"]["partner_name"], "Produtor");
}

#[tokio::test]
async fn a_full_company_lists_the_preview_with_its_body() {
    let (server, _) = server().await;

    let operation = listed(&server, FULL, COMPANY).await.unwrap();

    assert_eq!(operation["method"], "POST");
    assert_eq!(operation["path"], "/titles/{id}/not-charged/preview");
    assert_eq!(operation["body"]["additionalProperties"], false);
    assert!(operation["body"]["properties"]["reason"].is_object());
}

#[tokio::test]
async fn a_company_consented_read_never_sees_nor_reaches_the_preview() {
    let (server, calls) = server().await;
    for (token, company) in [(TOKEN, COMPANY), (WRITER, COMPANY), (MULTI, COMPANY_B)] {
        assert!(
            listed(&server, token, company).await.is_none(),
            "{token} {company}"
        );

        let (error, answer) = read(&server, token, arguments(company)).await;

        assert!(error, "{token} {company} {answer}");
        assert_eq!(
            answer,
            json!("Operação não disponível para o assistente."),
            "{token} {company}"
        );
    }
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_preview_requires_company_id_even_with_one_company() {
    let (server, calls) = server().await;
    let mut arguments = arguments(COMPANY);
    arguments.as_object_mut().unwrap().remove("company_id");

    let (error, answer) = read(&server, FULL, arguments).await;

    assert!(error, "{answer}");
    assert!(
        answer
            .as_str()
            .unwrap()
            .starts_with("Pergunte ao membro em qual empresa."),
        "{answer}"
    );
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_invalid_body_is_refused_before_any_call() {
    let (server, calls) = server().await;
    let mut wrong_type = body();
    wrong_type["amount"] = json!("mil");
    let mut channel = body();
    channel["channel"] = json!("session");
    let mut connection = body();
    connection["assistant_connection_id"] = json!(COMPANY);
    let mut no_version = body();
    no_version.as_object_mut().unwrap().remove("version");
    for wrong in [
        Value::Null,
        json!({}),
        wrong_type,
        channel,
        connection,
        no_version,
    ] {
        let mut arguments = arguments(COMPANY);
        arguments["body"] = wrong.clone();

        let (error, answer) = read(&server, FULL, arguments).await;

        assert!(error, "{wrong} {answer}");
    }
    let mut query = arguments(COMPANY);
    query["query"] = json!({ "channel": "session" });
    let (error, answer) = read(&server, FULL, query).await;
    assert!(error, "{answer}");
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_body_naming_an_employee_is_refused_before_any_call() {
    let (server, calls) = server().await;
    for reason in [
        "Combinado com Funcionário: não será cobrado.".to_owned(),
        format!("Combinado: não será cobrado {EMPLOYEE}."),
    ] {
        let mut arguments = arguments(COMPANY);
        arguments["body"]["reason"] = json!(reason);

        let (error, answer) = read(&server, FULL, arguments).await;

        assert!(error, "{reason} {answer}");
        assert_eq!(answer, json!(crate::privacy::UNAVAILABLE), "{reason}");
    }
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_non_owner_gets_the_api_refusal() {
    let (server, calls) = server().await;

    let (error, answer) = read(&server, BOTH, arguments(COMPANY_B)).await;

    assert!(error, "{answer}");
    assert_eq!(answer, json!("Só o dono da empresa pode fazer isso."));
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn preview_write_cannot_name_the_preview() {
    let (server, calls) = server().await;

    let (error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "items": [{ "operation_id": ID, "path_params": { "id": TITLE }, "body": body() }] }),
        )
        .await;

    assert!(
        error && text.contains("Operação não disponível para o assistente."),
        "{text}"
    );
    assert!(!text.contains("\"confirmation\""), "{text}");
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn apply_confirmed_cannot_name_the_preview() {
    let (server, calls) = server().await;

    let (error, text) = server
        .call_as(
            FULL,
            "apply_confirmed",
            json!({
                "confirmation": "scc_test",
                "items": [{ "method": "POST", "path": format!("/titles/{TITLE}/not-charged/preview"), "body": body() }],
            }),
        )
        .await;

    assert!(error, "{text}");
    assert!(text.contains("O lote mudou"), "{text}");
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_path_naming_a_payroll_title_is_refused_before_any_call() {
    let (server, calls) = server_with_payroll(Some(PAYROLL_TITLE)).await;
    let mut arguments = arguments(COMPANY);
    arguments["path"] = json!({ "id": PAYROLL_TITLE });

    let (error, answer) = read(&server, FULL, arguments).await;

    assert!(error, "{answer}");
    assert_eq!(answer, json!(crate::privacy::UNAVAILABLE));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_path_naming_an_employee_partner_is_refused_before_any_call() {
    let (server, calls) = server().await;
    let mut arguments = arguments(COMPANY);
    arguments["path"] = json!({ "id": EMPLOYEE });

    let (error, answer) = read(&server, FULL, arguments).await;

    assert!(error, "{answer}");
    assert_eq!(answer, json!(crate::privacy::UNAVAILABLE));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_get_read_with_a_body_is_refused() {
    let (server, calls) = server().await;

    let (error, answer) = read(
        &server,
        FULL,
        json!({ "operation_id": "party_partner_list", "body": { "type": "producer" } }),
    )
    .await;

    assert!(error, "{answer}");
    assert_eq!(answer, json!("body só vale para uma prévia (method POST)."));
    assert!(calls.lock().unwrap().is_empty());
}
