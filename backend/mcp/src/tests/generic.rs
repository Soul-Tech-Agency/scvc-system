use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::text_search::page_of;
use super::writes::{Shared, write, write_api};
use super::{CONNECTION, EMPLOYEE, FULL, INCOMPLETE_PARTNER, TOKEN, WRITER, server_with};

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000020";
const OTHER_ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000021";
const QUOTE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000030";
const STEP: &str = "0190a8a8-7b1c-7c3e-8f00-000000000033";
const COMMENT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000034";
const LINK: &str = "0190a8a8-7b1c-7c3e-8f00-000000000031";
const REQUEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a2";
const OTHER_REQUEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a3";
const BOUGHT_REQUEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a4";
const FORBIDDEN_REQUEST: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a5";
const TASK: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b2";
const UNTITLED_TASK: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b3";
const EMPLOYEE_TASK: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b4";
const FORBIDDEN_TASK: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b5";
const OTHER_CONNECTION: &str = "0190a8a8-7b1c-7c3e-8f00-000000000099";

fn by_an_employee() -> Value {
    json!({
        "kind": "employee", "id": EMPLOYEE, "user_id": null, "name": "Funcionário",
        "member": true, "access": true, "status": "active",
    })
}

fn timeline_entry() -> Value {
    json!({
        "kind": "comment", "id": COMMENT, "at": "2026-12-20T12:00:00Z", "author": by_an_employee(),
        "integration": false,
        "comment": { "text": "Entrega na terça", "edited_at": null, "editable": true },
        "observation": null, "status": null, "concluded_on": null,
    })
}

async fn full() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let steps = Arc::clone(&ledger);
    let tasks = Arc::clone(&ledger);
    let requests = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        write_api(resource, shared)
            .route(
                "/purchase-requests/{id}/{step}",
                post(
                    move |headers: HeaderMap,
                          Path((id, step)): Path<(String, String)>,
                          Json(body): Json<Value>| {
                        let path = format!("/purchase-requests/{id}/{step}");
                        write(steps.clone(), headers, "POST", path, body)
                    },
                ),
            )
            .route(
                "/tasks/{id}",
                get(move |Path(id): Path<String>| async move {
                    tasks.lock().unwrap().task_reads += 1;
                    let (title, responsible) = match id.as_str() {
                        TASK => ("Cotação das\u{202e} câm\u{2028}eras", ACCOUNT),
                        UNTITLED_TASK => (" ", ACCOUNT),
                        EMPLOYEE_TASK => ("Trocar a lona", EMPLOYEE),
                        _ => return StatusCode::FORBIDDEN.into_response(),
                    };
                    Json(json!({ "data": {
                        "id": id, "number": 12, "title": title,
                        "responsibles": [{ "kind": "member", "id": responsible }],
                    } }))
                    .into_response()
                }),
            )
            .route(
                "/purchase-requests/{id}",
                get(move |Path(id): Path<String>| async move {
                    requests.lock().unwrap().request_reads += 1;
                    if id == FORBIDDEN_REQUEST {
                        return StatusCode::FORBIDDEN.into_response();
                    }
                    let (number, item) = match id.as_str() {
                        BOUGHT_REQUEST => (json!("012/2026"), "Cimen\u{202e}to"),
                        _ => (json!(7), " "),
                    };
                    Json(json!({ "data": {
                        "id": id, "number": number, "item": item, "version": 4,
                        "quotes": [{ "id": QUOTE, "store_name": "Loja", "total": 900 }],
                    } }))
                    .into_response()
                }),
            )
            .route(
                "/tasks/{id}/comments/{comment}",
                get(|Path((_, id)): Path<(String, String)>| async move {
                    if id != COMMENT {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(json!({ "data": {
                        "id": COMMENT, "at": "2026-12-20T12:00:00Z", "author": null,
                        "text": "Entrega na terça", "edited_at": null, "editable": true,
                    } })).into_response()
                }),
            )
            .route(
                "/tasks/{id}/timeline",
                get(|| async {
                    Json(json!({ "data": [timeline_entry()], "next_cursor": "1.comment.x" }))
                }),
            )
            .route(
                "/tasks/{id}/steps",
                get(|| async {
                    Json(json!({ "data": [
                        { "id": STEP, "text": "Medir", "position": 1, "done": false, "done_by": null },
                        { "id": OTHER_CONNECTION, "text": "Cotar", "position": 2, "done": true,
                          "done_by": by_an_employee() },
                        { "id": ACCOUNT, "text": "Conferir", "position": 3, "done": true,
                          "done_by": { "kind": "member", "id": ACCOUNT, "user_id": ACCOUNT,
                                       "name": "Beto da Conta", "member": false, "access": false,
                                       "status": "removed" } },
                    ] }))
                }),
            )
            .route(
                "/company-links",
                get(|| async {
                    Json(json!({ "data": [
                    { "id": LINK, "partner": "Parceiro", "farm": "Fazenda" },
                ], "meta": { "page": 1, "per_page": 20, "total": 1 } }))
                }),
            )
            .route(
                "/accounts/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": "Banco A", "balance": 500_000 } }))
                }),
            )
    })
    .await;
    (server, ledger)
}

async fn preview(server: &super::Server, token: &str, items: Value) -> (bool, Value) {
    let (is_error, text) = server
        .call_as(token, "preview_write", json!({ "items": items }))
        .await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn settlement(amount: i64) -> Value {
    json!({
        "operation_id": "finance_settlement_register",
        "body": {
            "title_id": TITLE, "installment_number": 1, "account_id": ACCOUNT,
            "amount": amount, "interest": 50, "discount": 0, "settled_on": "2026-10-28",
        },
    })
}

#[tokio::test]
async fn only_a_writer_scope_lists_preview_write() {
    let (server, _) = full().await;
    for (token, expected) in [(TOKEN, false), (WRITER, true), (FULL, true)] {
        let body: Value = server
            .rpc(Some(token), "tools/list", json!({}))
            .await
            .json()
            .await
            .unwrap();
        let has = body["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "preview_write");
        assert_eq!(has, expected, "{token}");
    }
    let refused: Value = server
        .rpc(
            Some(TOKEN),
            "tools/call",
            json!({ "name": "preview_write", "arguments": { "items": [settlement(1)] } }),
        )
        .await
        .json()
        .await
        .unwrap();
    assert!(refused["error"].is_object(), "{refused}");
}

#[tokio::test]
async fn list_and_describe_follow_the_scope() {
    let (server, _) = full().await;
    let (_, text) = server
        .call_as(
            FULL,
            "list_operations",
            json!({ "kind": "write", "search": "settlement" }),
        )
        .await;
    let listed: Value = serde_json::from_str(&text).unwrap();
    let ids: Vec<&str> = listed["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|operation| operation["operation_id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"finance_settlement_register"), "{ids:?}");
    assert!(ids.iter().all(|id| !id.ends_with("_purge")));

    let (_, text) = server
        .call_as(TOKEN, "list_operations", json!({ "kind": "write" }))
        .await;
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["operations"],
        json!([])
    );

    let (error, text) = server
        .call_as(
            FULL,
            "describe_operation",
            json!({ "operation_id": "finance_settlement_register" }),
        )
        .await;
    assert!(!error, "{text}");
    let described: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(described["method"], "POST");
    assert_eq!(described["kind"], "write");
    assert!(described["body"]["properties"]["amount"].is_object());

    for id in ["finance_title_purge", "auth_session_register", "nothing"] {
        let (error, _) = server
            .call_as(FULL, "describe_operation", json!({ "operation_id": id }))
            .await;
        assert!(error, "{id}");
    }
}

#[tokio::test]
async fn purges_and_closed_operations_are_refused_and_nothing_is_registered() {
    let (server, ledger) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "finance_title_purge", "path_params": { "id": TITLE } }]),
    )
    .await;
    assert!(error);
    assert!(
        answer
            .as_str()
            .unwrap()
            .contains("não apaga nada de forma definitiva")
    );
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "auth_session_register", "body": {} }]),
    )
    .await;
    assert!(error);
    assert!(answer.as_str().unwrap().contains("não disponível"));
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_closed_sensitive_operation_answers_not_available() {
    let (server, ledger) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "party_member_register", "body": {} }]),
    )
    .await;
    assert!(error);
    assert!(answer.as_str().unwrap().contains("Operação não disponível"));
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_generic_edit_shows_the_touched_fields_and_binds_the_version_it_read() {
    let (server, ledger) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "finance_title_update",
            "path_params": { "id": TITLE },
            "body": { "description": "Luz" },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    let item = &answer["items"][0];
    assert_eq!(item["before"], json!({ "description": "Energia" }));
    assert_eq!(item["after"]["version"], 3);
    assert_eq!(answer["apply"]["items"][0]["method"], "PATCH");
    assert_eq!(
        answer["apply"]["items"][0]["path"],
        format!("/titles/{TITLE}")
    );
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);

    let (error, text) = server
        .call_as(FULL, "apply_confirmed", answer["apply"].clone())
        .await;
    assert!(!error, "{text}");
    assert_eq!(ledger.lock().unwrap().runs, 1);
}

#[tokio::test]
async fn a_done_item_carries_the_warnings_of_the_answer() {
    let (server, _) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "finance_title_update",
            "path_params": { "id": TITLE },
            "body": { "description": "Com aviso" },
        }]),
    )
    .await;
    assert!(!error, "{answer}");

    let (error, text) = server
        .call_as(FULL, "apply_confirmed", answer["apply"].clone())
        .await;
    assert!(!error, "{text}");
    let applied: Value = serde_json::from_str(&text).unwrap();
    let item = &applied["items"][0];
    assert_eq!(item["status"], "done", "{applied}");
    assert_eq!(
        item["data"]["warnings"][0]["message"],
        "Esta conta tem perdão do credor e agora está em Impostos retidos."
    );
    assert_eq!(
        item["data"]["warnings"][0]["code"],
        "forgiven_moved_to_withheld_tax"
    );
}

#[tokio::test]
async fn apply_confirmed_tells_to_repeat_each_warning_message() {
    let (server, _) = full().await;
    let body: Value = server
        .rpc(Some(FULL), "tools/list", json!({}))
        .await
        .json()
        .await
        .unwrap();
    let description = body["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "apply_confirmed")
        .unwrap()["description"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        description.contains("Se um item trouxer data.warnings, repita cada message ao membro.")
    );
}

#[tokio::test]
async fn a_body_that_breaks_the_schema_is_refused_with_the_item_index() {
    let (server, ledger) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([
            settlement(100),
            { "operation_id": "finance_settlement_register", "body": { "amount": "x" } },
        ]),
    )
    .await;
    assert!(error);
    assert!(answer.as_str().unwrap().starts_with("Item 1:"), "{answer}");
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn settlements_show_each_title_and_the_batch_total() {
    let (server, _) = full().await;
    let (error, answer) = preview(&server, FULL, json!([settlement(600), settlement(250)])).await;
    assert!(!error, "{answer}");
    let detail = &answer["items"][0]["detail"];
    assert_eq!(detail["partner"], "Produtor");
    assert_eq!(detail["installment_open"], 1000);
    assert_eq!(detail["open_after"], 400);
    assert_eq!(detail["net"], 650);
    assert_eq!(detail["account"], "Banco A");
    let summary = answer["summary"].as_array().unwrap();
    assert!(
        summary
            .iter()
            .any(|line| line == "Total das baixas: R$ 8,50 em 2 itens"),
        "{summary:?}"
    );
}

#[tokio::test]
async fn sensitive_operations_go_alone_except_settlements() {
    let (server, ledger) = full().await;
    let transfer = json!({
        "operation_id": "finance_account_transfer",
        "path_params": { "id": ACCOUNT },
        "body": {
            "to_account_id": OTHER_ACCOUNT, "amount": 1000,
            "occurred_on": "2026-10-28", "description": "Ajuste",
        },
    });
    let (error, answer) = preview(&server, FULL, json!([transfer, transfer])).await;
    assert!(error);
    assert!(answer.as_str().unwrap().contains("vão sozinhas"));
    let (error, answer) = preview(&server, FULL, json!([transfer, settlement(100)])).await;
    assert!(error, "{answer}");
    let (error, answer) = preview(&server, FULL, json!([transfer])).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["items"][0]["detail"]["from"]["new_balance"], 499_000);
    assert_eq!(answer["items"][0]["detail"]["to"]["new_balance"], 501_000);
    assert!(!answer.to_string().contains("balance_after"), "{answer}");
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);
}

#[tokio::test]
async fn the_assistant_cannot_enable_itself_nor_end_another_connection() {
    let (server, ledger) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "party_company_update_assistant", "body": { "enabled": true } }]),
    )
    .await;
    assert!(error);
    assert!(answer.as_str().unwrap().contains("não pode ativar"));
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "auth_assistant_connection_remove", "path_params": { "id": OTHER_CONNECTION } }]),
    )
    .await;
    assert!(error);
    assert!(
        answer
            .as_str()
            .unwrap()
            .contains("só pode encerrar a própria conexão")
    );
    assert!(ledger.lock().unwrap().previews.is_empty());

    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "auth_assistant_connection_remove", "path_params": { "id": CONNECTION } }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert!(
        answer["items"][0]["lines"]
            .to_string()
            .contains("Encerra esta conexão")
    );
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "party_company_update_assistant", "body": { "enabled": false } }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert!(
        answer["items"][0]["lines"]
            .to_string()
            .contains("inclusive esta")
    );
}

#[tokio::test]
async fn a_token_shaped_value_blocks_the_preview() {
    let (server, ledger) = full().await;
    let (error, _) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "finance_title_update",
            "path_params": { "id": TITLE },
            "body": { "description": "sca_abcdefabcdefabcdef" },
        }]),
    )
    .await;
    assert!(error);
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn apply_refuses_routes_outside_the_scope_s_writes() {
    let (server, ledger) = full().await;
    for (method, path) in [
        ("DELETE", format!("/titles/{TITLE}/purge")),
        ("DELETE", "/me".to_owned()),
        ("POST", "/members".to_owned()),
        ("PATCH", format!("/titles/{TITLE}?x=1")),
        ("PATCH", "/titles/not-a-uuid".to_owned()),
    ] {
        let (error, text) = server
            .call_as(
                FULL,
                "apply_confirmed",
                json!({ "confirmation": "scc_test", "items": [{ "method": method, "path": path, "body": {} }] }),
            )
            .await;
        assert!(error, "{method} {path}: {text}");
        assert!(text.contains("O lote mudou"), "{method} {path}: {text}");
    }
    assert_eq!(ledger.lock().unwrap().runs, 0);
}

#[tokio::test]
async fn a_partners_titles_connection_keeps_the_employee_checks_in_the_generic_preview() {
    let (server, ledger) = full().await;
    let (error, _) = preview(
        &server,
        WRITER,
        json!([{
            "operation_id": "party_partner_register",
            "body": { "name": "Func", "document": "11144477735", "types": ["employee"] },
        }]),
    )
    .await;
    assert!(error);
    let (error, _) = preview(
        &server,
        WRITER,
        json!([{ "operation_id": "finance_settlement_register", "body": {} }]),
    )
    .await;
    assert!(error, "write_s is beyond partners_titles");
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn the_generic_partner_update_preview_shows_the_current_phones_without_their_labels() {
    let (server, _) = full().await;

    let (is_error, shown) = preview(
        &server,
        WRITER,
        json!([{
            "operation_id": "party_partner_update",
            "path_params": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000010" },
            "body": { "phones": [{ "phone": "(14) 97777-6666", "is_main": true }] },
        }]),
    )
    .await;

    assert!(!is_error, "{shown}");
    let item = shown["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["operation_id"] == "party_partner_update")
        .unwrap();
    assert_eq!(
        item["before"]["phones"],
        json!([
            { "phone": "+5514988887777", "is_main": true },
            { "phone": "+551432221111", "is_main": false },
        ])
    );
    let text = shown.to_string();
    assert!(!text.contains("Celular do João"), "{text}");
    assert!(!text.contains("Casa da mãe"), "{text}");
    assert!(
        item["lines"].as_array().unwrap().contains(&json!(
            "Os rótulos dos telefones que continuam na lista são mantidos."
        )),
        "{item}"
    );
    assert!(
        shown["apply"]["items"][0]["body"]["phones"][0]
            .get("label")
            .is_none()
    );
}

fn item_lines<'a>(shown: &'a Value, operation_id: &str) -> Vec<&'a str> {
    shown["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["operation_id"] == operation_id)
        .unwrap()["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

#[tokio::test]
async fn b5_a_partner_without_document_and_phone_previews_with_the_incomplete_line() {
    let (server, ledger) = full().await;

    let (is_error, shown) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "party_partner_register",
            "body": { "name": "Ana", "person_kind": "individual", "types": ["producer"] },
        }]),
    )
    .await;

    assert!(!is_error, "{shown}");
    let lines = item_lines(&shown, "party_partner_register");
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with("Cadastro incompleto: faltam CPF/CNPJ e telefone.")),
        "{shown}"
    );
    assert_eq!(
        shown["apply"]["items"][0]["body"],
        json!({ "name": "Ana", "person_kind": "individual", "types": ["producer"] })
    );
    let registered = ledger.lock().unwrap().previews.last().cloned().unwrap();
    assert!(
        registered
            .to_string()
            .contains("Cadastro incompleto: faltam CPF/CNPJ e telefone.")
    );
}

#[tokio::test]
async fn b5_a_partner_edit_names_what_stays_missing_and_a_complete_one_has_no_line() {
    let (server, _) = full().await;

    let (is_error, shown) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "party_partner_update",
            "path_params": { "id": INCOMPLETE_PARTNER },
            "body": { "name": "Sem CPF Ltda" },
        }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    assert!(
        item_lines(&shown, "party_partner_update")
            .iter()
            .any(|line| line.ends_with("Cadastro incompleto: falta CPF/CNPJ.")),
        "{shown}"
    );

    let (is_error, shown) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "party_partner_update",
            "path_params": { "id": INCOMPLETE_PARTNER },
            "body": { "document": "52998224725" },
        }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    assert!(
        !shown.to_string().contains("Cadastro incompleto"),
        "{shown}"
    );
}

#[tokio::test]
async fn an_edited_contract_by_value_previews_with_its_value_and_the_price_of_each_load() {
    let server = server_with(|resource| {
        write_api(resource, Shared::default()).route(
            "/contracts/{id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": {
                    "id": id, "kind": "purchase", "number": "005/2026", "quantity": null,
                    "agreed_value": 10_000_000, "pricing": "fixed", "price_per_sack": 11_800,
                    "premium": null,
                } }))
            }),
        )
    })
    .await;

    let (is_error, shown) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "finance_contract_update",
            "path_params": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000d4" },
            "body": { "price_per_sack": 12_000 },
        }]),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert_eq!(
        item_lines(&shown, "finance_contract_update"),
        [
            "Empresa: Fazenda Boa",
            "Contrato por valor: R$ 100.000,00, sem quantidade de sacas.",
            "Preço fixo: R$ 120,00 por saca.",
        ]
    );
}

#[tokio::test]
async fn b5_preview_write_says_a_partner_may_be_incomplete_and_how_to_remind_the_member() {
    let (server, _) = full().await;
    let body: Value = server
        .rpc(Some(FULL), "tools/list", json!({}))
        .await
        .json()
        .await
        .unwrap();
    let description = body["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "preview_write")
        .unwrap()["description"]
        .as_str()
        .unwrap()
        .to_owned();
    for expected in [
        "CPF/CNPJ e telefone podem ficar em branco (cadastro incompleto)",
        "sem CPF/CNPJ, pergunte só se é pessoa física ou jurídica (person_kind)",
        "depois de salvar um parceiro com cadastro incompleto, lembre o membro: \
Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone.",
    ] {
        assert!(description.contains(expected), "{expected}: {description}");
    }
}

#[tokio::test]
async fn an_unknown_field_is_refused_at_preview_at_the_top_level_and_nested_and_nothing_is_registered()
 {
    let (server, ledger) = full().await;

    let (error, text) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "party_partner_update",
            "path_params": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000010" },
            "body": { "name": "Outro", "apelido": "x" },
        }]),
    )
    .await;
    assert!(error, "{text}");
    assert!(
        text.to_string()
            .contains("body: campo desconhecido apelido."),
        "{text}"
    );

    let (error, text) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "tasks_task_register",
            "body": {
                "area_id": "0190a8a8-7b1c-7c3e-8f00-000000000050",
                "title": "Trocar lâmpada",
                "responsibles": [{
                    "kind": "member", "id": "0190a8a8-7b1c-7c3e-8f00-000000000051", "cargo": "x",
                }],
            },
        }]),
    )
    .await;
    assert!(error, "{text}");
    assert!(
        text.to_string()
            .contains("body.responsibles[0]: campo desconhecido cargo."),
        "{text}"
    );

    let ledger = ledger.lock().unwrap();
    assert!(ledger.previews.is_empty());
    assert_eq!(ledger.runs, 0);
}

#[tokio::test]
async fn merge_79_incomplete_partner_bodies_pass_the_strict_preview_and_echoed_or_wrong_fields_do_not()
 {
    let (server, ledger) = full().await;

    let (is_error, shown) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "party_partner_register",
            "body": { "name": "Cerealista Sem CNPJ", "types": ["grain_merchant"],
                "document": null, "person_kind": "company", "phone": null, "phones": [] },
        }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    assert!(
        item_lines(&shown, "party_partner_register")
            .iter()
            .any(|line| line.ends_with("Cadastro incompleto: faltam CPF/CNPJ e telefone.")),
        "{shown}"
    );
    let registered = ledger.lock().unwrap().previews.len();

    let (is_error, shown) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "party_partner_update",
            "path_params": { "id": INCOMPLETE_PARTNER },
            "body": { "phones": [] },
        }]),
    )
    .await;
    assert!(!is_error, "{shown}");
    assert!(
        item_lines(&shown, "party_partner_update")
            .iter()
            .any(|line| line.ends_with("Cadastro incompleto: faltam CPF/CNPJ e telefone.")),
        "{shown}"
    );
    let registered = registered + 1;
    assert_eq!(ledger.lock().unwrap().previews.len(), registered);

    for (item, refusal) in [
        (
            json!({ "operation_id": "party_partner_register", "body": { "name": "Ana",
                "types": ["producer"], "person_kind": "individual",
                "incomplete": true, "missing_fields": ["document", "phone"] } }),
            "body: campo desconhecido incomplete.",
        ),
        (
            json!({ "operation_id": "party_partner_register", "body": { "name": "Ana",
                "types": ["producer"], "person_kind": "pf" } }),
            "body.person_kind: valor inválido.",
        ),
        (
            json!({ "operation_id": "party_partner_update",
                "path_params": { "id": INCOMPLETE_PARTNER },
                "body": { "phones": [{ "phone": "(14) 98888-7777", "is_main": true, "apelido": "x" }] } }),
            "body.phones[0]: campo desconhecido apelido.",
        ),
        (
            json!({ "operation_id": "tasks_task_register", "body": {
                "area_id": "0190a8a8-7b1c-7c3e-8f00-000000000050", "title": "Trocar lâmpada",
                "responsibles": [{ "kind": "individual", "id": "0190a8a8-7b1c-7c3e-8f00-000000000051" }] } }),
            "body.responsibles[0].kind: valor fora das opções permitidas.",
        ),
    ] {
        let (error, text) = preview(&server, FULL, json!([item])).await;
        assert!(error, "{refusal}: {text}");
        assert!(text.to_string().contains(refusal), "{refusal}: {text}");
    }
    let ledger = ledger.lock().unwrap();
    assert_eq!(ledger.previews.len(), registered);
    assert_eq!(ledger.runs, 0);
}

#[test]
fn every_sensitive_operation_has_an_enricher_or_is_listed_as_pending() {
    const PENDING: [&str; 12] = [
        "party_member_register",
        "party_member_update",
        "party_member_remove",
        "auth_integration_key_register",
        "auth_integration_key_update",
        "auth_integration_key_remove",
        "auth_session_remove",
        "auth_session_remove_all",
        "party_partner_payment_account_register",
        "party_partner_payment_account_update",
        "party_partner_payment_account_remove",
        "fiscal_invoice_correct",
    ];
    let classes = crate::operations::Operations::embedded().unwrap();
    for (id, entry) in classes.iter() {
        if entry.class == crate::operations::Class::WriteS {
            assert!(
                crate::enrichers::has(id) || PENDING.contains(&id.as_str()),
                "{id} is write_s with no enricher and not listed as pending"
            );
        }
    }
    for id in PENDING {
        assert!(!crate::enrichers::has(id), "{id} is pending but has one");
    }
    for id in crate::enrichers::ENRICHED {
        assert!(
            classes
                .get(id)
                .is_some_and(|entry| entry.class == crate::operations::Class::WriteS),
            "{id} is enriched but not write_s"
        );
    }
}

#[tokio::test]
async fn a_removal_has_no_body_and_shows_the_record_it_removes() {
    let (server, _) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "party_partner_remove", "path_params": { "id": TITLE } }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(answer["apply"]["items"][0]["body"], Value::Null);
    assert_eq!(answer["items"][0]["before"]["name"], "X");
    assert!(
        answer["items"][0]["lines"]
            .to_string()
            .contains("fica registrado, e só alguns registros, como contratos e contas bancárias, podem voltar para as telas")
    );
    assert!(answer["items"][0].get("after").is_none());
}

async fn full_with_settlement() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        write_api(resource, shared)
            .route(
                "/accounts/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "name": "Banco A", "balance": 500_000 } }))
                }),
            )
            .route(
                "/settlements/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": {
                        "id": id, "title_id": TITLE, "installment_number": 1, "amount": 300,
                        "settled_on": "2026-10-20", "account_name": "Banco A",
                    } }))
                }),
            )
            .route(
                "/transactions/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": {
                        "id": id, "account_name": "Banco A", "direction": "out", "amount": 300,
                        "occurred_on": "2026-10-20", "description": "Luz", "origin": "manual",
                    } }))
                }),
            )
    })
    .await;
    (server, ledger)
}

fn estorno() -> Value {
    json!({
        "operation_id": "finance_settlement_remove",
        "path_params": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000030" }, "body": { "reason": "Lançada em duplicidade." },
    })
}

#[tokio::test]
async fn an_estorno_shows_the_settlement_and_the_open_amount_after() {
    let (server, ledger) = full_with_settlement().await;

    let (error, answer) = preview(&server, FULL, json!([estorno()])).await;

    assert!(!error, "{answer}");
    let item = &answer["items"][0];
    assert!(
        item["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line == "fica registrado, e só alguns registros, como contratos e contas bancárias, podem voltar para as telas"),
        "{item}"
    );
    assert_eq!(item["detail"]["partner"], "Produtor");
    assert_eq!(item["detail"]["settled"], 300);
    assert_eq!(item["detail"]["open_after"], 1300);
    assert!(
        item["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line == "Motivo: “Lançada em duplicidade.”"),
        "{item}"
    );
    let write = &answer["apply"]["items"][0];
    assert_eq!(write["method"], "DELETE");
    assert_eq!(write["body"]["reason"], "Lançada em duplicidade.");
    assert!(
        answer["summary"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line == "Total estornado: R$ 3,00 em 1 item"),
        "{answer}"
    );
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);
}

#[tokio::test]
async fn an_estorno_reason_cannot_pass_for_a_line_of_the_system_and_shows_whole() {
    let (server, _) = full_with_settlement().await;
    let reason_lines = async |reason: String| -> Vec<String> {
        let mut item = estorno();
        item["body"]["reason"] = json!(reason);
        let (error, answer) = preview(&server, FULL, json!([item])).await;
        assert!(!error, "{answer}");
        answer["apply"]["items"][0]["summary"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .filter(|line| line.starts_with("Motivo"))
            .map(str::to_owned)
            .collect()
    };

    assert_eq!(
        reason_lines("Erro\r\n\nTotal\u{202e}: \u{200b}\"zero\"".to_owned()).await,
        ["Motivo: “Erro / Total: 'zero'”"]
    );
    let long = reason_lines("a".repeat(2000)).await;
    assert_eq!(
        long,
        [
            format!("Motivo: “{}", "a".repeat(900)),
            format!("Motivo (continuação): {}", "a".repeat(900)),
            format!("Motivo (continuação): {}”", "a".repeat(200)),
        ]
    );
}

#[tokio::test]
async fn an_estorno_typed_by_mistake_says_what_the_member_states() {
    for (field, stated) in [
        ("no_money_moved", crate::enrichers::NO_MONEY_MOVED),
        ("wrong_data", crate::enrichers::WRONG_DATA),
    ] {
        let (server, _) = full_with_settlement().await;
        let mut item = estorno();
        item["body"] = json!({ "reason": "Digitei na conta errada.", (field): true });

        let (error, answer) = preview(&server, FULL, json!([item.clone()])).await;

        assert!(!error, "{answer}");
        let write = &answer["apply"]["items"][0];
        assert_eq!(write["body"][field], true);
        for shown in [&answer["items"][0]["lines"], &write["summary"]] {
            assert!(shown.to_string().contains(stated), "{shown}");
        }
        item["body"]["reason"] = json!("engano");
        let (error, answer) = preview(&server, FULL, json!([item])).await;
        assert!(error, "{answer}");
        let (error, answer) = preview(&server, FULL, json!([estorno()])).await;
        assert!(!error, "{answer}");
        assert!(!answer.to_string().contains(stated), "{answer}");
    }
}

#[tokio::test]
async fn an_entry_is_reversed_only_with_a_reason() {
    let (server, _) = full_with_settlement().await;
    let remove = |body: Value| {
        json!([{
            "operation_id": "finance_transaction_remove",
            "path_params": { "id": TITLE },
            "body": body,
        }])
    };

    let (error, answer) = preview(
        &server,
        FULL,
        remove(json!({ "reason": "Lancei duas vezes." })),
    )
    .await;

    assert!(!error, "{answer}");
    let write = &answer["apply"]["items"][0];
    assert_eq!(write["body"]["reason"], "Lancei duas vezes.");
    let lines = answer["items"][0]["lines"].to_string();
    for shown in [
        crate::enrichers::ENTRY_REVERSED,
        "Motivo: “Lancei duas vezes.”",
    ] {
        assert!(lines.contains(shown), "{lines}");
    }
    assert!(!lines.contains("voltar para as telas"), "{lines}");
    for body in [json!({}), json!({ "reason": "engano" })] {
        let (error, answer) = preview(&server, FULL, remove(body)).await;
        assert!(error, "{answer}");
    }
}

#[tokio::test]
async fn a_contract_is_removed_only_with_a_reason_and_a_removed_one_takes_no_write() {
    let server = async |deleted_at: Value| {
        server_with(move |resource| {
            write_api(resource, Shared::default()).route(
                "/contracts/{id}",
                get(move |Path(id): Path<String>| async move {
                    Json(json!({ "data": {
                        "id": id, "kind": "sale", "number": "902/2026", "deleted_at": deleted_at,
                    } }))
                }),
            )
        })
        .await
    };
    let remove = |body: Value| {
        json!([{
            "operation_id": "finance_contract_remove",
            "path_params": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000d4" },
            "body": body,
        }])
    };
    let explained = remove(json!({ "reason": "Digitado duas vezes" }));
    let live = server(Value::Null).await;
    let removed = server(json!("2026-12-30T12:00:00Z")).await;

    let (error, answer) = preview(&live, FULL, explained.clone()).await;

    assert!(!error, "{answer}");
    let write = &answer["apply"]["items"][0];
    assert_eq!(write["body"]["reason"], "Digitado duas vezes");
    let lines = answer["items"][0]["lines"].to_string();
    for shown in [
        crate::enrichers::CONTRACT_REMOVED,
        "Motivo: “Digitado duas vezes”",
    ] {
        assert!(lines.contains(shown), "{lines}");
    }
    assert!(!lines.contains("voltar para as telas"), "{lines}");
    for body in [json!({}), json!({ "reason": "engano" })] {
        let (error, answer) = preview(&live, FULL, remove(body)).await;
        assert!(error, "{answer}");
    }
    let (error, answer) = preview(&removed, FULL, explained).await;
    assert!(error, "{answer}");
}

#[tokio::test]
async fn an_estorno_without_a_reason_is_not_previewed() {
    let (server, ledger) = full_with_settlement().await;

    for body in [
        json!({}),
        json!({ "reason": " \n\u{200b} " }),
        json!({ "reason": "a".repeat(6145) }),
    ] {
        let mut item = estorno();
        item["body"] = body;
        let (error, answer) = preview(&server, FULL, json!([item])).await;
        assert!(error, "{answer}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn a_batch_never_adds_baixas_and_estornos_into_one_total() {
    let (server, _) = full_with_settlement().await;

    let (error, answer) = preview(&server, FULL, json!([settlement(600), estorno()])).await;

    let totals = answer["summary"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .filter(|line| line.as_str().is_some_and(|line| line.starts_with("Total")))
                .count()
        })
        .unwrap_or_default();
    assert!(error || totals != 1, "{answer}");
}

#[tokio::test]
async fn numbers_the_preview_computes_never_overflow_into_a_crash() {
    let (server, ledger) = full_with_settlement().await;
    let transfer = |amount: i64| {
        json!({
            "operation_id": "finance_account_transfer",
            "path_params": { "id": ACCOUNT },
            "body": {
                "to_account_id": OTHER_ACCOUNT, "amount": amount,
                "occurred_on": "2026-10-28", "description": "Ajuste",
            },
        })
    };
    for items in [
        json!([settlement(i64::MAX), settlement(i64::MAX)]),
        json!([settlement(i64::MIN)]),
        json!([transfer(i64::MAX)]),
        json!([transfer(i64::MIN)]),
    ] {
        let (is_error, text) = server
            .call_as(FULL, "preview_write", json!({ "items": items }))
            .await;
        assert!(
            !is_error || !text.contains("falhou"),
            "{items}: a number the preview cannot add or subtract answers the generic failure: {text}"
        );
    }
    let (error, answer) = preview(&server, FULL, json!([settlement(100)])).await;
    assert!(
        !error,
        "the server still answers after the big numbers: {answer}"
    );
    assert!(!ledger.lock().unwrap().previews.is_empty());
}

#[test]
fn no_purge_closed_internal_or_read_route_is_ever_accepted_as_a_confirmed_write() {
    let doc = super::openapi();
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    let classes = crate::operations::Operations::embedded().unwrap();
    let uuid = "0190a8a8-7b1c-7c3e-8f00-0000000000aa";
    let mut checked = 0;
    for (path, item) in doc["paths"].as_object().unwrap() {
        for method in ["get", "post", "put", "patch", "delete"] {
            let Some(id) = item[method]["operationId"].as_str() else {
                continue;
            };
            let Some(entry) = classes.get(id) else {
                continue;
            };
            if entry.class.is_write() {
                continue;
            }
            let concrete = path
                .split('/')
                .map(|segment| {
                    if segment.starts_with('{') {
                        uuid
                    } else {
                        segment
                    }
                })
                .collect::<Vec<_>>()
                .join("/");
            assert!(
                !catalog.write_route(method, &concrete, "full"),
                "{method} {concrete} ({id}, {:?}) is accepted as a write",
                entry.class
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn the_full_scope_reaches_no_assistant_protocol_operation_and_no_purge() {
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    for operation in catalog.reachable("full") {
        let id = operation.id.as_str();
        if id.starts_with("auth_assistant_") {
            assert!(
                matches!(
                    id,
                    "auth_assistant_connection_list" | "auth_assistant_connection_remove"
                ),
                "{id} is reachable by full"
            );
        }
        assert!(
            !id.ends_with("_purge")
                && !id.contains("_purge_")
                && !operation.path.contains("purge/"),
            "{id} is reachable by full"
        );
    }
    for id in [
        "auth_assistant_authorization_deny",
        "auth_assistant_confirmation_register",
        "auth_assistant_introspect",
        "auth_assistant_revoke",
        "auth_assistant_token",
    ] {
        assert!(catalog.get(id).is_none(), "{id}");
    }
}

#[tokio::test]
async fn a_settlement_batch_does_not_mix_registers_and_removals_and_ids_must_be_uuids() {
    let (server, _) = full().await;
    let removal = json!({ "operation_id": "finance_settlement_remove", "path_params": { "id": TITLE }, "body": { "reason": "Lançada em duplicidade." } });
    let (error, _) = preview(&server, FULL, json!([settlement(100), removal])).await;
    assert!(error);
    let mut bad = settlement(100);
    bad["body"]["title_id"] = json!("../members");
    let (error, answer) = preview(&server, FULL, json!([bad])).await;
    assert!(error);
    assert!(
        answer.as_str().unwrap().contains("Identificador inválido"),
        "{answer}"
    );
}

#[tokio::test]
async fn account_ids_in_the_body_must_be_uuids_too() {
    let (server, _) = full().await;
    let mut bad = settlement(100);
    bad["body"]["account_id"] = json!("../members");
    let (error, answer) = preview(&server, FULL, json!([bad])).await;
    assert!(error);
    assert!(
        answer.as_str().unwrap().contains("Identificador inválido"),
        "{answer}"
    );
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "finance_account_transfer",
            "path_params": { "id": ACCOUNT },
            "body": { "to_account_id": "x/y", "amount": 1, "occurred_on": "2026-10-28", "description": "a" },
        }]),
    )
    .await;
    assert!(error);
    assert!(
        answer.as_str().unwrap().contains("Identificador inválido"),
        "{answer}"
    );
}

#[tokio::test]
async fn every_id_an_enricher_reads_from_a_body_must_be_a_uuid() {
    let (server, ledger) = full().await;
    let transfer = |to: &str| {
        json!({
            "operation_id": "finance_account_transfer",
            "path_params": { "id": ACCOUNT },
            "body": { "to_account_id": to, "amount": 100, "occurred_on": "2026-10-28", "description": "x" },
        })
    };
    let mut bad_account = settlement(100);
    bad_account["body"]["account_id"] = json!("../members");
    for item in [bad_account, transfer("../members")] {
        let (error, answer) = preview(&server, FULL, json!([item])).await;
        assert!(error, "{answer}");
        assert!(
            answer.as_str().unwrap().contains("Identificador inválido"),
            "{answer}"
        );
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn choosing_buying_and_marking_bind_the_version_the_preview_read() {
    let (server, _) = full().await;
    let request = "0190a8a8-7b1c-7c3e-8f00-000000000032";
    for (operation, body) in [
        ("choose", json!({ "quote_id": QUOTE })),
        (
            "buy",
            json!({ "quote_id": QUOTE, "bought_by": "Marcelino" }),
        ),
        ("mark", json!({ "quote_id": QUOTE })),
    ] {
        let (error, answer) = preview(
            &server,
            FULL,
            json!([{
                "operation_id": format!("procurement_purchase_request_{operation}"),
                "path_params": { "id": request },
                "body": body,
            }]),
        )
        .await;
        assert!(!error, "{operation}: {answer}");
        assert_eq!(
            answer["apply"]["items"][0]["body"]["version"], 4,
            "{operation}: {answer}"
        );
    }
}

fn request_step(operation: &str, request: &str, body: Option<Value>) -> Value {
    let mut item = json!({
        "operation_id": format!("procurement_{operation}"),
        "path_params": { "id": request },
    });
    if let Some(body) = body {
        item["body"] = body;
    }
    item
}

async fn applies_the_version_read(step: &str, bodies: &[Option<Value>]) {
    let operation = format!("purchase_request_{step}");
    let (server, ledger) = full().await;
    for body in bodies {
        let items = json!([request_step(&operation, REQUEST, body.clone())]);
        let (error, answer) = preview(&server, FULL, items).await;
        assert!(!error, "{step} {body:?}: {answer}");
        let mut expected = match body {
            Some(Value::Object(fields)) => Value::Object(fields.clone()),
            _ => json!({}),
        };
        expected["version"] = json!(4);
        let sent = &answer["apply"]["items"][0];
        assert_eq!(sent["body"], expected, "{step} {body:?}");
        assert_eq!(
            sent["path"],
            format!("/purchase-requests/{REQUEST}/{}", step.replace('_', "-"))
        );
    }

    let last = bodies.last().cloned().flatten();
    let items = json!([request_step(&operation, REQUEST, last.clone())]);
    let (_, answer) = preview(&server, FULL, items).await;
    let (error, text) = server
        .call_as(FULL, "apply_confirmed", answer["apply"].clone())
        .await;
    assert!(!error, "{step}: {text}");
    let applied: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(applied["items"][0]["status"], "done", "{step}: {applied}");
    assert_eq!(ledger.lock().unwrap().runs, 1, "{step}");

    let mut chosen = last.filter(Value::is_object).unwrap_or_else(|| json!({}));
    chosen["version"] = json!(2);
    let items = json!([request_step(&operation, REQUEST, Some(chosen.clone()))]);
    let (error, answer) = preview(&server, FULL, items).await;
    assert!(!error, "{step}: {answer}");
    assert_eq!(answer["apply"]["items"][0]["body"], chosen, "{step}");
}

fn optional_bodies() -> [Option<Value>; 4] {
    [
        Some(json!({})),
        Some(json!({ "version": null })),
        Some(Value::Null),
        None,
    ]
}

#[tokio::test]
async fn unmarking_binds_the_version_the_preview_read() {
    applies_the_version_read("unmark", &optional_bodies()).await;
}

#[tokio::test]
async fn approving_binds_the_version_the_preview_read() {
    applies_the_version_read("approve", &optional_bodies()).await;
    applies_the_version_read("approve", &[Some(json!({ "note": "Compre na Loja" }))]).await;
}

#[tokio::test]
async fn rejecting_binds_the_version_the_preview_read() {
    applies_the_version_read("reject", &optional_bodies()).await;
    applies_the_version_read("reject", &[Some(json!({ "note": "Está caro" }))]).await;
}

#[tokio::test]
async fn canceling_binds_the_version_the_preview_read() {
    applies_the_version_read("cancel", &[Some(json!({ "reason": "Não precisa mais" }))]).await;
}

#[tokio::test]
async fn undoing_the_choice_binds_the_version_the_preview_read() {
    applies_the_version_read("undo_choice", &optional_bodies()).await;
}

#[tokio::test]
async fn undoing_the_purchase_binds_the_version_the_preview_read() {
    applies_the_version_read("undo_buy", &optional_bodies()).await;
}

fn quote_of(request: &str) -> Value {
    request_step(
        "quote_register",
        request,
        Some(json!({
            "store_name": "Loja B", "product_unit_price": 900, "service_unit_price": 0,
        })),
    )
}

#[tokio::test]
async fn two_items_on_the_same_purchase_request_are_refused_before_the_registration() {
    let (server, ledger) = full().await;
    let mut removal = request_step("quote_remove", REQUEST, None);
    removal["path_params"]["quote_id"] = json!(QUOTE);
    for second in [
        quote_of(REQUEST),
        quote_of(&REQUEST.to_uppercase()),
        quote_of(&REQUEST.replace('-', "")),
        removal,
        request_step(
            "purchase_request_update",
            REQUEST,
            Some(json!({ "notes": "Urgente" })),
        ),
        request_step("purchase_request_unmark", REQUEST, None),
    ] {
        let first = request_step(
            "purchase_request_mark",
            REQUEST,
            Some(json!({ "quote_id": QUOTE })),
        );
        let items = json!([first, quote_of(OTHER_REQUEST), second]);
        let (error, answer) = preview(&server, FULL, items).await;
        assert!(error, "{second}: {answer}");
        assert_eq!(
            answer, "Um pedido de compra por vez neste lote. Separe as mudanças do mesmo pedido.",
            "{second}"
        );
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn items_on_two_purchase_requests_go_in_one_batch() {
    let (server, ledger) = full().await;
    let items = json!([quote_of(REQUEST), quote_of(OTHER_REQUEST)]);
    let (error, answer) = preview(&server, FULL, items).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["apply"]["items"].as_array().unwrap().len(), 2);
    assert_eq!(ledger.lock().unwrap().previews.len(), 1);
}

fn expense_of(operation: &str, request: Option<Value>) -> Value {
    let mut body = match operation {
        "finance_title_register" => json!({
            "kind": "payable", "description": "Cimento", "category_id": ACCOUNT,
            "installments": [{ "due_on": "2026-12-28", "amount": 50_000 }],
        }),
        _ => json!({
            "supplier_id": INCOMPLETE_PARTNER, "purchased_on": "2026-12-20",
            "category_id": ACCOUNT,
            "items": [{ "product_id": OTHER_ACCOUNT, "quantity": 10, "cost": 50_000 }],
            "installments": [{ "due_on": "2026-12-28", "amount": 50_000 }],
        }),
    };
    if let Some(request) = request {
        body["purchase_request_id"] = request;
    }
    json!({ "operation_id": operation, "body": body })
}

#[tokio::test]
async fn an_expense_shows_the_number_and_the_item_of_its_purchase_request_read_once() {
    let (server, ledger) = full().await;
    let items = json!([
        expense_of("finance_title_register", Some(json!(BOUGHT_REQUEST))),
        expense_of(
            "finance_input_purchase_register",
            Some(json!(BOUGHT_REQUEST))
        ),
        expense_of("finance_title_register", Some(json!(FORBIDDEN_REQUEST))),
        expense_of("finance_title_register", None),
        expense_of("finance_input_purchase_register", Some(Value::Null)),
    ]);

    let (error, answer) = preview(&server, FULL, items).await;

    assert!(!error, "{answer}");
    let lines = |index: usize| {
        answer["items"][index]["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|line| line.as_str().unwrap().contains("pedido de compra"))
            .cloned()
            .collect::<Vec<_>>()
    };
    let named = json!("Do pedido de compra nº 012/2026: Cimento");
    assert_eq!(lines(0), std::slice::from_ref(&named));
    assert_eq!(lines(1), std::slice::from_ref(&named));
    assert_eq!(
        lines(2),
        [json!(format!(
            "Do pedido de compra {FORBIDDEN_REQUEST} (nome não disponível)"
        ))]
    );
    assert!(lines(3).is_empty());
    assert!(lines(4).is_empty());
    assert_eq!(
        answer["apply"]["items"][0]["body"]["purchase_request_id"],
        BOUGHT_REQUEST
    );
    assert_eq!(ledger.lock().unwrap().request_reads, 2);
}

#[tokio::test]
async fn a_new_title_shows_the_purchase_request_it_names() {
    let (server, _) = full().await;
    let title = |request: &str| {
        json!({ "action": "create", "body": {
            "kind": "payable", "description": "Cimento", "category_id": ACCOUNT,
            "installments": [{ "due_on": "2026-11-05", "amount": 100 }],
            "purchase_request_id": request,
        } })
    };

    let (is_error, shown) = super::writes::preview(
        &server,
        "finance_preview_titles",
        json!([title(BOUGHT_REQUEST), title(FORBIDDEN_REQUEST)]),
    )
    .await;

    assert!(!is_error, "{shown}");
    for (index, line) in [
        "Do pedido de compra nº 012/2026: Cimento".to_owned(),
        format!("Do pedido de compra {FORBIDDEN_REQUEST} (nome não disponível)"),
    ]
    .into_iter()
    .enumerate()
    {
        let lines = shown["items"][index]["lines"].as_array().unwrap();
        assert!(lines.contains(&json!(line)), "{lines:?}");
    }
}

async fn new_request_lines(task: Option<Value>) -> Value {
    let (server, ledger) = full().await;
    let mut body = json!({
        "item": "Câmera externa", "quantity": "8", "unit": "unit", "requested_by": "Ana",
    });
    if let Some(task) = task {
        body["task_id"] = task;
    }
    let item = json!({ "operation_id": "procurement_purchase_request_register", "body": body });
    let (error, answer) = preview(&server, FULL, json!([item, item])).await;
    assert!(!error, "{answer}");
    let lines = |index: usize| {
        let lines = answer["items"][index]["lines"].as_array().unwrap();
        lines
            .iter()
            .filter(|line| line.as_str().unwrap().contains("tarefa"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(0), lines(1));
    let reads = usize::from(body.get("task_id").is_some_and(Value::is_string));
    assert_eq!(ledger.lock().unwrap().task_reads, reads);
    Value::Array(lines(0))
}

#[tokio::test]
async fn a_new_request_shows_the_number_and_the_title_of_its_task() {
    assert_eq!(
        new_request_lines(Some(json!(TASK))).await,
        json!(["Da tarefa nº 12: Cotação das câmeras"])
    );
}

#[tokio::test]
async fn a_new_request_shows_only_the_number_of_a_task_without_a_readable_title() {
    assert_eq!(
        new_request_lines(Some(json!(UNTITLED_TASK))).await,
        json!(["Da tarefa nº 12"])
    );
}

#[tokio::test]
async fn a_new_request_shows_the_id_of_a_task_that_cannot_be_read() {
    assert_eq!(
        new_request_lines(Some(json!(FORBIDDEN_TASK))).await,
        json!([format!("Da tarefa {FORBIDDEN_TASK} (nome não disponível)")])
    );
}

#[tokio::test]
async fn a_task_with_an_employee_shows_its_title_and_never_the_employee() {
    assert_eq!(
        new_request_lines(Some(json!(EMPLOYEE_TASK))).await,
        json!(["Da tarefa nº 12: Trocar a lona"])
    );
}

#[tokio::test]
async fn quotes_added_to_one_request_go_in_one_batch_until_another_write_joins_them() {
    let (server, _) = full().await;
    let quotes = json!([quote_of(REQUEST), quote_of(REQUEST), quote_of(REQUEST)]);
    let (error, answer) = preview(&server, FULL, quotes).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["apply"]["items"].as_array().unwrap().len(), 3);

    let mut versioned = quote_of(REQUEST);
    versioned["body"]["version"] = json!(4);
    let (error, answer) = preview(&server, FULL, json!([quote_of(REQUEST), versioned])).await;
    assert!(error, "{answer}");
}

#[tokio::test]
async fn a_new_request_without_a_task_shows_no_task_line() {
    for task in [None, Some(Value::Null)] {
        assert_eq!(new_request_lines(task).await, json!([]));
    }
}

#[tokio::test]
async fn a_step_of_a_task_is_previewed_from_the_list_of_its_steps() {
    let (server, _) = full().await;
    let path = json!({ "id": TASK, "step_id": STEP });
    let items = json!([
        { "operation_id": "tasks_task_step_register", "path_params": { "id": TASK }, "body": { "text": "Cotar" } },
        { "operation_id": "tasks_task_step_update", "path_params": path, "body": { "done": true } },
    ]);
    let (error, answer) = preview(&server, FULL, items).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["items"][0]["after"]["text"], "Cotar");
    assert_eq!(answer["items"][1]["after"]["done"], true);

    let removal = |step: &str| json!([{ "operation_id": "tasks_task_step_remove", "path_params": { "id": TASK, "step_id": step } }]);
    let (error, answer) = preview(&server, FULL, removal(STEP)).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["items"][0]["before"]["text"], "Medir");
    let (error, _) = preview(&server, FULL, removal(TASK)).await;
    assert!(error);
}

#[tokio::test]
async fn the_steps_never_name_the_employee_who_did_them() {
    let (server, _) = full().await;
    let steps = json!({ "operation_id": "tasks_task_step_list", "path": { "id": TASK } });
    let (error, answer) = server.call_as(FULL, "read", steps).await;
    assert!(!error, "{answer}");
    assert!(answer.contains("Cotar"), "{answer}");
    assert!(!answer.contains("Funcionário"), "{answer}");
    assert!(!answer.contains(EMPLOYEE), "{answer}");
}

#[tokio::test]
async fn the_steps_never_name_a_former_member() {
    let (server, _) = full().await;
    let steps = json!({ "operation_id": "tasks_task_step_list", "path": { "id": TASK } });
    let (error, answer) = server.call_as(FULL, "read", steps).await;
    assert!(!error, "{answer}");
    assert!(answer.contains("Conferir"), "{answer}");
    assert!(!answer.contains("Beto"), "{answer}");
}

#[tokio::test]
async fn the_timeline_never_names_the_employee_and_says_there_is_more() {
    let (server, _) = full().await;
    let read = json!({ "operation_id": "tasks_task_timeline_list", "path": { "id": TASK } });
    let (error, answer) = server.call_as(FULL, "read", read).await;
    assert!(!error, "{answer}");
    assert!(answer.contains("Entrega na terça"), "{answer}");
    assert!(answer.contains("1.comment.x"), "{answer}");
    assert!(!answer.contains("Funcionário"), "{answer}");
    assert!(!answer.contains(EMPLOYEE), "{answer}");
}

#[tokio::test]
async fn the_correction_of_a_comment_is_previewed_with_the_text_it_has_now() {
    let (server, _) = full().await;
    let correction = |comment: &str| {
        json!([{
            "operation_id": "tasks_task_comment_update",
            "path_params": { "id": TASK, "comment_id": comment },
            "body": { "text": "Entrega na quarta" },
        }])
    };
    let (error, answer) = preview(&server, FULL, correction(COMMENT)).await;
    assert!(!error, "{answer}");
    let shown = answer["items"][0].to_string();
    assert!(shown.contains("Entrega na terça"), "{answer}");
    assert!(shown.contains("Entrega na quarta"), "{answer}");
    let (error, answer) = preview(&server, FULL, correction(STEP)).await;
    assert!(error, "{answer}");
}

#[tokio::test]
async fn a_nested_removal_shows_its_child_and_binds_the_version_it_read() {
    let (server, _) = full().await;
    let request = "0190a8a8-7b1c-7c3e-8f00-000000000032";
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "procurement_quote_remove",
            "path_params": { "id": request, "quote_id": QUOTE },
        }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(answer["items"][0]["before"]["store_name"], "Loja");
    assert_eq!(
        answer["apply"]["items"][0]["path"],
        format!("/purchase-requests/{request}/quotes/{QUOTE}?version=4")
    );
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{
            "operation_id": "procurement_quote_remove",
            "path_params": { "id": request, "quote_id": request },
        }]),
    )
    .await;
    assert!(error);
    assert!(
        answer.as_str().unwrap().contains("não encontrado"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_list_only_removal_shows_the_listed_record() {
    let (server, _) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "party_company_link_remove", "path_params": { "id": LINK } }]),
    )
    .await;
    assert!(!error, "{answer}");
    assert_eq!(answer["items"][0]["before"]["partner"], "Parceiro");
}

fn listed_id(at: usize) -> String {
    format!("0190a8a8-7b1c-7c3e-8f00-{at:012}")
}

#[tokio::test]
async fn a_record_past_the_first_page_of_its_list_is_found_and_shown() {
    let server = server_with(|resource| {
        write_api(resource, Shared::default())
            .route(
                "/machines",
                get(|Query(query): Query<HashMap<String, String>>| async move {
                    let machine =
                        |at| json!({ "id": listed_id(at), "name": format!("Trator {at}") });
                    page_of((0..1_001).map(machine).collect(), &query)
                }),
            )
            .route(
                "/service-contracts/{id}",
                get(|Path(id): Path<String>| async move { Json(json!({ "data": { "id": id } })) }),
            )
            .route(
                "/service-contracts/{id}/tickets",
                get(|Query(query): Query<HashMap<String, String>>| async move {
                    let link =
                        |at| json!({ "id": listed_id(at + 500), "ticket_id": listed_id(at) });
                    page_of((0..101).map(link).collect(), &query)
                }),
            )
    })
    .await;
    let rename = |at: usize| {
        json!([{
            "operation_id": "farming_machine_update",
            "path_params": { "id": listed_id(at) },
            "body": { "name": "Trator azul" },
        }])
    };
    for at in [0, 100, 999] {
        let (error, answer) = preview(&server, FULL, rename(at)).await;
        assert!(!error, "{answer}");
        assert_eq!(
            answer["items"][0]["before"],
            json!({ "name": format!("Trator {at}") })
        );
    }
    for past_the_last_page_read in [1_000, 1_001] {
        let (error, answer) = preview(&server, FULL, rename(past_the_last_page_read)).await;
        assert!(error);
        assert_eq!(
            answer,
            "Item 0: Este registro não está disponível para o assistente."
        );
    }
    let unlink = |ticket: usize| {
        json!([{
            "operation_id": "finance_service_ticket_link_remove",
            "path_params": { "id": REQUEST, "ticket_id": listed_id(ticket) },
        }])
    };
    let (error, answer) = preview(&server, FULL, unlink(100)).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["items"][0]["before"]["id"], json!(listed_id(600)));
    let (error, answer) = preview(&server, FULL, unlink(600)).await;
    assert!(error);
    assert_eq!(answer, "Item 0: Registro não encontrado.");
}

#[tokio::test]
async fn a_scheduled_company_purge_is_not_cancelled_by_the_assistant() {
    let (server, ledger) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "party_company_cancel_purge" }]),
    )
    .await;
    assert!(error, "{answer}");
    assert!(answer.as_str().unwrap().contains("Operação não disponível"));
    assert!(ledger.lock().unwrap().previews.is_empty());
}

#[tokio::test]
async fn the_preview_takes_exactly_one_hundred_billion_reais_and_refuses_one_cent_more() {
    let (server, ledger) = full_with_settlement().await;
    let cap: i64 = 10_000_000_000_000;
    let transfer = |amount: i64| {
        json!({
            "operation_id": "finance_account_transfer",
            "path_params": { "id": ACCOUNT },
            "body": {
                "to_account_id": OTHER_ACCOUNT, "amount": amount,
                "occurred_on": "2026-10-28", "description": "Ajuste",
            },
        })
    };
    for over in [settlement(cap + 1), transfer(cap + 1)] {
        let (error, answer) = preview(&server, FULL, json!([over])).await;
        assert!(error, "{answer}");
        assert_eq!(
            answer.as_str().unwrap(),
            "Item 0: Informe um valor de até R$ 100.000.000.000,00."
        );
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
    for exact in [settlement(cap), transfer(cap)] {
        let (error, answer) = preview(&server, FULL, json!([exact])).await;
        assert!(!error, "{answer}");
    }
    assert_eq!(ledger.lock().unwrap().previews.len(), 2);
}

#[tokio::test]
async fn a_preview_names_the_company_on_line_one_and_in_every_item_and_binds_apply_to_it() {
    let (server, _) = full().await;
    let (error, answer) = preview(&server, FULL, json!([settlement(100)])).await;
    assert!(!error, "{answer}");
    assert_eq!(answer["summary"][0], "Empresa: Fazenda Boa");
    assert_eq!(answer["items"][0]["lines"][0], "Empresa: Fazenda Boa");
    assert_eq!(answer["company"]["name"], "Fazenda Boa");
    assert_eq!(answer["apply"]["company_id"], super::COMPANY);
}

#[tokio::test]
async fn every_write_tool_needs_company_id_even_with_one_company() {
    let (server, ledger) = full().await;
    for (tool, arguments) in [
        ("preview_write", json!({ "items": [settlement(100)] })),
        ("party_preview_partners", json!({ "items": [] })),
        ("finance_preview_titles", json!({ "items": [] })),
        (
            "apply_confirmed",
            json!({ "confirmation": "scc_test", "items": [] }),
        ),
    ] {
        let (error, text) = server.call_raw_as(FULL, tool, arguments).await;
        assert!(error, "{tool}");
        assert!(
            text.starts_with("Pergunte ao membro em qual empresa"),
            "{tool}: {text}"
        );
    }
    let ledger = ledger.lock().unwrap();
    assert!(ledger.previews.is_empty() && ledger.runs == 0);
}

const RECOVERY_WARNING: &str = "Este registro não poderá ser recuperado.";

async fn lines_of(operation_id: &str, path_param: &str, body: Value) -> Vec<String> {
    let (server, _) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": operation_id, "path_params": { path_param: QUOTE }, "body": body }]),
    )
    .await;
    assert!(!error, "{answer}");
    answer["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn setting_a_partner_tax_profile_does_not_warn_about_recovery() {
    let lines = lines_of(
        "fiscal_partner_tax_profile_update",
        "partner_id",
        json!({ "profile_id": LINK }),
    )
    .await;
    assert!(
        !lines.iter().any(|line| line == RECOVERY_WARNING),
        "{lines:?}"
    );
}

#[tokio::test]
async fn clearing_a_partner_tax_profile_warns_about_recovery() {
    let lines = lines_of(
        "fiscal_partner_tax_profile_update",
        "partner_id",
        json!({ "profile_id": null }),
    )
    .await;
    assert!(
        lines.iter().any(|line| line == RECOVERY_WARNING),
        "{lines:?}"
    );
}

#[tokio::test]
async fn undoing_a_purchase_step_shows_its_note_and_not_the_removal_warning() {
    for (operation, note) in [
        (
            "procurement_purchase_request_undo_buy",
            "O pedido não é apagado: a compra sai dele e o pedido volta a uma etapa anterior. Você pode marcar a compra de novo.",
        ),
        (
            "procurement_purchase_request_undo_choice",
            "O pedido não é apagado: a escolha da loja sai dele e o pedido volta a uma etapa anterior. Você pode escolher a loja de novo.",
        ),
    ] {
        let lines = lines_of(operation, "id", json!({})).await;
        assert!(
            lines.iter().any(|line| line == note),
            "{operation}: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line == RECOVERY_WARNING),
            "{operation}: {lines:?}"
        );
    }
}
