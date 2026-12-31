//! A preview isn't ready while the write lacks a reason the API refuses it without.

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, EMPLOYEE, FULL, server_with};
use crate::catalog::Catalog;
use crate::enrichers::missing_reason;

const ONE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a1";
const TWO: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a2";

const FORBIDDEN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a3";
const LINKED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a4";
const NAMED: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a5";
const KEEP_AND_REVERT: [&str; 2] = [
    "weighing_ticket_scale_removal_keep",
    "weighing_ticket_scale_removal_revert",
];

/// The preview, with no reason, of a write on a ticket excluded at the scale.
async fn preview(operation: &str, ticket: &str) -> (bool, String) {
    let server = server_with(|resource| {
        write_api(resource, Shared::default()).route(
            "/tickets/{id}",
            get(|Path(id): Path<String>| async move {
                if id == FORBIDDEN {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(json!({ "error": { "code": "forbidden", "message": "Sem permissão." } })),
                    )
                        .into_response();
                }
                Json(json!({ "data": {
                    "id": id, "source_document": "Romaneio 77",
                    "driver": if id == NAMED { "Levado por Funcionário" } else { "Levado por João" },
                    "participants": [{ "partner_id": if id == LINKED { EMPLOYEE } else { TWO } }],
                    "scale_removal": { "reason": null },
                } }))
                .into_response()
            }),
        )
    })
    .await;
    server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [
                { "operation_id": operation, "path_params": { "id": ticket }, "body": {} },
            ] }),
        )
        .await
}

async fn goes_on_without(ticket: &str) {
    for operation in KEEP_AND_REVERT {
        let (is_error, text) = preview(operation, ticket).await;

        assert!(!is_error, "{operation}: {text}");
        let shown: Value = serde_json::from_str(&text).unwrap();
        assert!(shown["items"][0]["before"].is_null(), "{text}");
        assert!(!shown["apply"].is_null(), "{text}");
        for hidden in ["Romaneio", "Levado", "Funcionário"] {
            assert!(!text.contains(hidden), "{text}");
        }
    }
}

#[tokio::test]
async fn a_removal_at_the_scale_with_no_reason_is_read_and_asked_for_one() {
    for operation in KEEP_AND_REVERT {
        let (is_error, text) = preview(operation, ONE).await;

        assert!(!is_error, "{operation}: {text}");
        let shown: Value = serde_json::from_str(&text).unwrap();
        let item = &shown["items"][0];
        assert_eq!(item["before"]["source_document"], "Romaneio 77", "{text}");
        assert_eq!(item["check"]["code"], "reason_required", "{text}");
    }
}

#[tokio::test]
async fn a_removal_at_the_scale_goes_on_when_the_member_may_not_read_the_ticket() {
    goes_on_without(FORBIDDEN).await;
}

#[tokio::test]
async fn a_removal_at_the_scale_goes_on_when_the_ticket_is_of_an_employee() {
    goes_on_without(LINKED).await;
}

#[tokio::test]
async fn a_removal_at_the_scale_goes_on_and_shows_no_text_that_names_an_employee() {
    goes_on_without(NAMED).await;
}

/// The write, its body, the saved record, the field asked, and its fewest characters.
fn asked() -> Vec<(&'static str, Value, Value, &'static str, usize)> {
    let quotes = json!({ "status": "quoting", "lowest_total": 900,
        "quotes": [{ "id": ONE, "total": 900 }, { "id": TWO, "total": 950 }] });
    let tax = json!({ "rate": "1.50", "active": true, "withheld_by_default": true });
    let removal = json!({ "scale_removal": { "reason": null } });
    let nothing = json!({});
    let mut cases = vec![
        (
            "inventory_movement_reverse",
            json!({}),
            json!({ "origin": "input_purchase", "kind": "entry" }),
            "reason",
            1,
        ),
        (
            "inventory_movement_reverse",
            json!({}),
            json!({ "origin": "manual", "kind": "transfer", "transfer_purpose": "purchase" }),
            "reason",
            1,
        ),
        (
            "tasks_task_change_status",
            json!({ "status": "canceled" }),
            nothing.clone(),
            "reason",
            1,
        ),
        (
            "procurement_purchase_request_choose",
            json!({ "quote_id": TWO }),
            quotes.clone(),
            "reason",
            1,
        ),
        (
            "procurement_purchase_request_buy",
            json!({ "quote_id": TWO }),
            quotes,
            "reason",
            1,
        ),
        (
            "finance_withholding_tax_update",
            json!({ "rate": "2" }),
            tax.clone(),
            "rate_reason",
            10,
        ),
        (
            "finance_withholding_tax_update",
            json!({ "active": false }),
            tax,
            "withholding_reason",
            10,
        ),
        (
            "finance_producer_withholding_update",
            json!({ "taxes": [{ "tax_id": ONE, "withheld": false }] }),
            json!({ "taxes": [{ "tax_id": ONE, "setting": null, "withheld_by_default": true }] }),
            "withholding_reason",
            10,
        ),
        (
            "weighing_ticket_repost",
            json!({ "harvest_id": TWO }),
            json!({ "direction": "outbound", "harvest_id": ONE }),
            "reason",
            3,
        ),
        (
            "weighing_ticket_scale_removal_keep",
            json!({}),
            removal.clone(),
            "reason",
            1,
        ),
        (
            "weighing_ticket_scale_removal_revert",
            json!({}),
            removal,
            "reason",
            1,
        ),
        (
            "weighing_ticket_scale_removal_reason_set",
            json!({ "reason": "other" }),
            nothing.clone(),
            "note",
            10,
        ),
    ];
    for (operation, least) in [
        ("procurement_purchase_request_cancel", 1),
        ("fiscal_invoice_cancel", 15),
        ("finance_waiver_shortfall_charge_dismiss", 1),
        ("finance_fixation_remove", 10),
        ("finance_harvest_closing_reopen", 10),
        ("finance_withholding_tax_remove", 10),
        ("weighing_ticket_update", 3),
        ("weighing_ticket_do_not_post", 3),
        ("weighing_ticket_do_not_post_undo", 3),
        ("weighing_ticket_remove", 3),
        ("weighing_ticket_revert", 3),
        ("weighing_ticket_scale_change_apply", 3),
        ("weighing_ticket_scale_change_decline", 3),
        ("weighing_ticket_scale_removal_reason_set", 1),
    ] {
        cases.push((operation, json!({}), nothing.clone(), "reason", least));
    }
    cases
}

#[test]
fn every_write_that_needs_a_reason_asks_for_it_until_it_is_long_enough() {
    let catalog = Catalog::embedded().unwrap();
    for (operation, body, before, field, least) in asked() {
        assert!(catalog.get(operation).is_some(), "{operation}");
        let with = |reason: Value| {
            let mut sent = body.clone();
            sent[field] = reason;
            missing_reason(operation, &sent, Some(&before))
        };

        let absent = missing_reason(operation, &body, Some(&before));

        let check = absent.unwrap_or_else(|| panic!("{operation} {field}"));
        assert_eq!(check["code"], "reason_required", "{operation}");
        let hint = check["hint"].as_str().unwrap();
        assert!(hint.contains(&format!("envie em {field}.")), "{hint}");
        assert!(with(json!(null)).is_some(), "{operation}");
        let short = format!("  {}  ", "a".repeat(least - 1));
        assert!(with(json!(short)).is_some(), "{operation}");
        assert!(with(json!("a".repeat(least))).is_none(), "{operation}");
    }
}

#[test]
fn a_write_that_needs_no_reason_is_asked_nothing() {
    let approved = json!({ "status": "approved", "lowest_total": 900,
        "quotes": [{ "id": TWO, "total": 950 }] });
    let tax = json!({ "rate": "1.50", "active": true, "withheld_by_default": false });
    for (operation, body, before) in [
        (
            "inventory_movement_reverse",
            json!({}),
            json!({ "origin": "manual", "kind": "exit" }),
        ),
        (
            "tasks_task_change_status",
            json!({ "status": "done" }),
            json!({}),
        ),
        (
            "procurement_purchase_request_choose",
            json!({ "quote_id": ONE }),
            json!({ "lowest_total": 900, "quotes": [{ "id": ONE, "total": 900 }] }),
        ),
        (
            "procurement_purchase_request_buy",
            json!({ "quote_id": TWO }),
            approved,
        ),
        (
            "finance_withholding_tax_update",
            json!({ "rate": "1.5", "active": true }),
            tax,
        ),
        (
            "finance_producer_withholding_update",
            json!({ "taxes": [{ "tax_id": ONE, "withheld": false }] }),
            json!({ "taxes": [{ "tax_id": ONE, "setting": false, "withheld_by_default": true }] }),
        ),
        (
            "weighing_ticket_repost",
            json!({ "harvest_id": ONE }),
            json!({ "direction": "outbound", "harvest_id": ONE }),
        ),
        (
            "weighing_ticket_repost",
            json!({ "harvest_id": TWO }),
            json!({ "direction": "inbound", "harvest_id": ONE }),
        ),
        (
            "weighing_ticket_scale_removal_keep",
            json!({}),
            json!({ "scale_removal": { "reason": "test" } }),
        ),
        ("party_partner_update", json!({}), json!({})),
    ] {
        assert_eq!(
            missing_reason(operation, &body, Some(&before)),
            None,
            "{operation}"
        );
    }
}
