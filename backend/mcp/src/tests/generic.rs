use std::sync::Arc;

use axum::extract::Path;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{CONNECTION, FULL, TOKEN, WRITER, server_with};

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000012";
const ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000020";
const OTHER_ACCOUNT: &str = "0190a8a8-7b1c-7c3e-8f00-000000000021";
const OTHER_CONNECTION: &str = "0190a8a8-7b1c-7c3e-8f00-000000000099";

async fn full() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        write_api(resource, shared).route(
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
async fn a_sensitive_operation_without_an_enricher_is_not_available_yet() {
    let (server, ledger) = full().await;
    let (error, answer) = preview(
        &server,
        FULL,
        json!([{ "operation_id": "party_member_register", "body": {} }]),
    )
    .await;
    assert!(error);
    assert!(
        answer
            .as_str()
            .unwrap()
            .contains("ainda não está disponível")
    );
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
    assert_eq!(
        answer["items"][0]["detail"]["from"]["balance_after"],
        499_000
    );
    assert_eq!(answer["items"][0]["detail"]["to"]["balance_after"], 501_000);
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

#[test]
fn every_sensitive_operation_has_an_enricher_or_is_listed_as_pending() {
    const PENDING: [&str; 15] = [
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
        "fiscal_invoice_issue",
        "fiscal_invoice_cancel",
        "fiscal_invoice_retry",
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
