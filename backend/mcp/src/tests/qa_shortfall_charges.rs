//! ADR 0034 D15.7, D15.10 (#84 S3-A): the four waiver shortfall charge operations reach the
//! assistant with their classes (list and get read, approve and dismiss write), and a dismiss
//! preview never puts the free-text reason (personal data) in any part of the preview: lines,
//! summary, registered summary, `before` or `after`; only `apply` carries it.

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write, write_api};
use super::{COMPANY, FULL, server_with};

const CHARGE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d1";
const REASON: &str = "Cliente parceiro desde 2019, combinado com o Zé";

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

fn charge(id: &str) -> Value {
    json!({ "data": {
        "id": id, "service_contract_id": "0190a8a8-7b1c-7c3e-8f00-0000000000d2",
        "service_contract_number": "005/2026", "partner_id": "0190a8a8-7b1c-7c3e-8f00-0000000000d3",
        "partner_name": "Porto Cereais", "product_id": "0190a8a8-7b1c-7c3e-8f00-0000000000d4",
        "product_name": "Soja", "quantity": 600_000, "original_quantity": 600_000, "reduced": false,
        "origin": "ticket_unlinked", "ticket_id": null, "ticket_scale_code": "7001",
        "fee_per_sack": 350, "value": null, "status": "pending", "due_on": null,
        "proposed_due_on": "2026-12-09", "reason": null, "cancel_cause": null,
        "created_by": null, "created_by_name": null, "decided_by": null, "decided_by_name": null,
        "decided_at": null, "version": 2, "created_at": "2026-12-01T12:00:00Z",
    } })
}

async fn server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = ledger.clone();
    let server = server_with(move |resource| {
        let dismisses = shared.clone();
        Router::new()
            .route("/company", get(grain_merchant))
            .fallback_service(
                write_api(resource, shared)
                    .route(
                        "/waiver-shortfall-charges/{id}",
                        get(|Path(id): Path<String>| async move { Json(charge(&id)) }),
                    )
                    .route(
                        "/waiver-shortfall-charges/{id}/dismiss",
                        post(
                            move |headers: HeaderMap,
                                  Path(id): Path<String>,
                                  Json(body): Json<Value>| {
                                write(
                                    dismisses.clone(),
                                    headers,
                                    "POST",
                                    format!("/waiver-shortfall-charges/{id}/dismiss"),
                                    body,
                                )
                            },
                        ),
                    ),
            )
    })
    .await;
    (server, ledger)
}

async fn call(server: &super::Server, tool: &str, arguments: Value) -> (bool, Value) {
    let (is_error, text) = server.call_as(FULL, tool, arguments).await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn dismiss() -> Value {
    json!({
        "operation_id": "finance_waiver_shortfall_charge_dismiss",
        "path_params": { "id": CHARGE },
        "body": { "version": 2, "reason": REASON },
    })
}

#[tokio::test]
async fn the_charges_are_read_by_list_and_get_and_written_by_approve_and_dismiss() {
    let (server, _) = server().await;

    let (is_error, reads) = server
        .call_as(
            FULL,
            "list_read_operations",
            json!({ "company_id": COMPANY }),
        )
        .await;
    assert!(!is_error, "{reads}");
    for id in [
        "finance_waiver_shortfall_charge_list",
        "finance_waiver_shortfall_charge_get",
    ] {
        assert!(reads.contains(id), "{id}: {reads}");
    }
    for id in [
        "finance_waiver_shortfall_charge_approve",
        "finance_waiver_shortfall_charge_dismiss",
    ] {
        assert!(!reads.contains(id), "{id}: {reads}");
    }

    let (is_error, listed) = call(
        &server,
        "list_operations",
        json!({ "company_id": COMPANY, "kind": "write", "search": "shortfall" }),
    )
    .await;
    assert!(!is_error, "{listed}");
    let mut ids: Vec<&str> = listed["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|operation| operation["operation_id"].as_str().unwrap())
        .collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        [
            "finance_waiver_shortfall_charge_approve",
            "finance_waiver_shortfall_charge_dismiss",
        ]
    );

    let (is_error, described) = call(
        &server,
        "describe_operation",
        json!({ "company_id": COMPANY, "operation_id": "finance_waiver_shortfall_charge_dismiss" }),
    )
    .await;
    assert!(!is_error, "{described}");
    assert_eq!(described["method"], "POST");
    assert_eq!(described["kind"], "write");
    assert_eq!(described["label"], "Dispensar cobrança de isenção excedida");
    let required = described["body"]["required"].as_array().unwrap();
    assert!(required.contains(&json!("reason")), "{described}");
    assert!(required.contains(&json!("version")), "{described}");
}

#[tokio::test]
async fn a_dismiss_preview_keeps_the_reason_out_of_its_lines_and_registered_summary() {
    let (server, ledger) = server().await;

    let (is_error, shown) = call(
        &server,
        "preview_write",
        json!({ "company_id": COMPANY, "items": [dismiss()] }),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert!(shown["apply"].is_object(), "{shown}");
    assert!(
        !shown["summary"].to_string().contains("Zé"),
        "{}",
        shown["summary"]
    );
    assert!(
        !shown["items"][0]["lines"].to_string().contains("Zé"),
        "{}",
        shown["items"][0]["lines"]
    );
    let mut previewed = shown.clone();
    previewed["apply"] = Value::Null;
    assert!(!previewed.to_string().contains("Zé"), "{previewed}");
    assert!(
        shown["items"][0]["after"].get("reason").is_none(),
        "{shown}"
    );
    assert_eq!(shown["apply"]["items"][0]["body"]["reason"], REASON);
    let registered = ledger.lock().unwrap().previews.last().cloned().unwrap();
    assert_eq!(registered.as_array().unwrap().len(), 1);
    let summary = registered[0]["summary"].to_string();
    assert!(!summary.contains("Zé"), "{summary}");
    assert!(!summary.contains("parceiro desde"), "{summary}");
    assert!(
        summary.contains("Dispensar cobrança de isenção excedida"),
        "{summary}"
    );
    assert_eq!(
        registered[0]["path"],
        format!("/waiver-shortfall-charges/{CHARGE}/dismiss")
    );
    assert_eq!(registered[0]["body"]["reason"], REASON);
    assert_eq!(registered[0]["body"]["version"], 2);

    let (is_error, applied) = call(&server, "apply_confirmed", shown["apply"].clone()).await;
    assert!(!is_error, "{applied}");
    assert_eq!(applied["items"][0]["status"], "done", "{applied}");
    assert_eq!(ledger.lock().unwrap().runs, 1);
}

#[tokio::test]
async fn a_dismiss_without_a_reason_or_with_an_unknown_field_is_refused_before_any_registration() {
    let (server, ledger) = server().await;

    for body in [
        json!({ "version": 2 }),
        json!({ "version": 2, "reason": REASON, "notify": true }),
    ] {
        let mut item = dismiss();
        item["body"] = body.clone();
        let (is_error, shown) = call(
            &server,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [item] }),
        )
        .await;
        assert!(is_error, "{body}: {shown}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}
