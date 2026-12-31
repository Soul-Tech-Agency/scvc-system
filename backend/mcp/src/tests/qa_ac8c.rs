//! QA for #111, AC-8c: employees, the time clock and the payroll never reach the assistant, in
//! every scope, through the generic reads, the catalog and the finance lists.

use axum::extract::Path;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::{EMPLOYEE, FULL, TOKEN, WRITER, fake_api, server_with};
use crate::privacy::EMPLOYEE_DATA;

const PAYROLL_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a1";
const FLAGGED_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a2";
const OPEN_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a3";
const EMPLOYEE_NAMED_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a4";
const PAYROLL_SETTLEMENT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b1";
const SCOPES: [&str; 3] = [TOKEN, WRITER, FULL];

fn title(id: &str) -> Value {
    match id {
        PAYROLL_TITLE => {
            json!({ "id": id, "origin": "employee_payment", "partner_id": EMPLOYEE, "partner_name": "Funcionário", "amount": "3000.00" })
        }
        FLAGGED_TITLE => {
            json!({ "id": id, "origin": "manual", "payroll": true, "partner_id": "p1", "amount": "100.00" })
        }
        EMPLOYEE_NAMED_TITLE => {
            json!({ "id": id, "origin": "manual", "payroll": false, "partner_id": EMPLOYEE, "partner_name": "Funcionário", "amount": "70.00" })
        }
        _ => {
            json!({ "id": id, "origin": "manual", "payroll": false, "partner_id": "p1", "partner_name": "Produtor", "amount": "50.00" })
        }
    }
}

async fn server() -> super::Server {
    server_with(|resource| {
        axum::Router::new()
            .route(
                "/titles",
                get(|| async {
                    Json(json!({ "data": [
                        title(PAYROLL_TITLE), title(FLAGGED_TITLE),
                        title(EMPLOYEE_NAMED_TITLE), title(OPEN_TITLE),
                    ], "meta": { "page": 1, "per_page": 20, "total": 4 } }))
                }),
            )
            .route(
                "/titles/{id}",
                get(|Path(id): Path<String>| async move { Json(json!({ "data": title(&id) })) }),
            )
            .route(
                "/settlements/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": { "id": id, "title_id": PAYROLL_TITLE, "amount": "3000.00" } }))
                }),
            )
            .fallback_service(fake_api(resource))
    })
    .await
}

#[tokio::test]
async fn staff_payroll_and_employee_payment_reads_are_refused_in_every_scope() {
    let server = server().await;
    for token in SCOPES {
        for operation_id in [
            "staff_employee_list",
            "staff_time_punch_list",
            "staff_time_sheet_day",
            "payroll_run_list",
            "payroll_provision_list",
            "payroll_rubric_list",
            "finance_employee_payment_list",
            "finance_employee_payment_summary",
            "finance_employee_payment_advance_split",
            "finance_employee_payment_month_salary",
        ] {
            let (is_error, text) = server
                .call_as(token, "read", json!({ "operation_id": operation_id }))
                .await;
            assert!(is_error, "{token} {operation_id}");
            assert_eq!(text, EMPLOYEE_DATA, "{token} {operation_id}");
        }
    }
}

#[tokio::test]
async fn the_catalog_offers_no_employee_operation_in_any_scope_but_the_two_without_employees() {
    let server = server().await;
    for token in SCOPES {
        for tool in ["list_read_operations", "list_operations"] {
            let (is_error, text) = server.call_as(token, tool, json!({})).await;
            if tool == "list_operations" && token != FULL {
                continue;
            }
            assert!(!is_error, "{token} {tool}: {text}");
            for forbidden in [
                "staff_",
                "finance_employee_payment_",
                "payroll_run",
                "payroll_rubric",
            ] {
                assert!(!text.contains(forbidden), "{token} {tool} {forbidden}");
            }
        }
    }
}

#[tokio::test]
async fn describing_an_employee_operation_is_refused_in_every_scope() {
    let server = server().await;
    for token in SCOPES {
        for operation_id in ["staff_employee_get", "payroll_run_get"] {
            let (is_error, _) = server
                .call_as(
                    token,
                    "describe_operation",
                    json!({ "operation_id": operation_id }),
                )
                .await;
            assert!(is_error, "{token} {operation_id}");
        }
    }
}

#[tokio::test]
async fn a_title_list_drops_payroll_titles_in_every_scope() {
    let server = server().await;
    for token in SCOPES {
        let (is_error, text) = server
            .call_as(
                token,
                "read",
                json!({ "operation_id": "finance_title_list" }),
            )
            .await;
        assert!(!is_error, "{token} {text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        let ids: Vec<&str> = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|record| record["id"].as_str())
            .collect();
        assert!(!ids.contains(&PAYROLL_TITLE), "{token} {text}");
        assert!(!ids.contains(&FLAGGED_TITLE), "{token} {text}");
        assert!(ids.contains(&OPEN_TITLE), "{token} {text}");
        assert!(!text.contains(EMPLOYEE), "{token} {text}");
        assert!(!text.contains("Funcionário"), "{token} {text}");
    }
}

#[tokio::test]
async fn a_title_list_filtered_to_payroll_or_to_an_employee_is_refused_in_every_scope() {
    let server = server().await;
    for token in SCOPES {
        for query in [
            json!({ "origin": "employee_payment" }),
            json!({ "payroll": true }),
            json!({ "payroll": "true" }),
            json!({ "partner_id": EMPLOYEE }),
        ] {
            let (is_error, _) = server
                .call_as(
                    token,
                    "read",
                    json!({ "operation_id": "finance_title_list", "query": query }),
                )
                .await;
            assert!(is_error, "{token} {query}");
        }
    }
}

#[tokio::test]
async fn one_payroll_title_is_refused_and_one_ordinary_title_is_read_in_every_scope() {
    let server = server().await;
    for token in SCOPES {
        for id in [PAYROLL_TITLE, FLAGGED_TITLE] {
            let (is_error, text) = server
                .call_as(
                    token,
                    "read",
                    json!({ "operation_id": "finance_title_get", "path": { "id": id } }),
                )
                .await;
            assert!(is_error, "{token} {id} {text}");
            assert!(!text.contains("3000"), "{token} {id} {text}");
        }
        let (is_error, text) = server
            .call_as(
                token,
                "read",
                json!({ "operation_id": "finance_title_get", "path": { "id": OPEN_TITLE } }),
            )
            .await;
        assert!(!is_error, "{token} {text}");
        let (is_error, text) = server
            .call_as(
                token,
                "read",
                json!({ "operation_id": "finance_title_get", "path": { "id": EMPLOYEE_NAMED_TITLE } }),
            )
            .await;
        assert!(!is_error, "{token} {text}");
        assert!(
            !text.contains(EMPLOYEE) && !text.contains("Funcionário"),
            "{token} {text}"
        );
    }
}

#[tokio::test]
async fn a_settlement_of_a_payroll_title_is_refused_in_every_scope() {
    let server = server().await;
    for token in SCOPES {
        let (is_error, text) = server
            .call_as(
                token,
                "read",
                json!({ "operation_id": "finance_settlement_get", "path": { "id": PAYROLL_SETTLEMENT } }),
            )
            .await;
        assert!(is_error, "{token} {text}");
        assert!(!text.contains("3000"), "{token} {text}");
        let (is_error, text) = server
            .call_as(
                token,
                "read",
                json!({ "operation_id": "finance_settlement_list", "query": { "title_id": PAYROLL_TITLE } }),
            )
            .await;
        assert!(is_error, "{token} {text}");
    }
}

#[tokio::test]
async fn the_charge_profiles_and_cost_centers_stay_readable_in_every_scope() {
    let server = server().await;
    for token in SCOPES {
        for operation_id in ["payroll_charge_profile_list", "payroll_cost_center_list"] {
            let (_, text) = server
                .call_as(token, "read", json!({ "operation_id": operation_id }))
                .await;
            assert_ne!(text, EMPLOYEE_DATA, "{token} {operation_id}");
        }
    }
}
