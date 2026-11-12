//! QA: nested write values are validated at preview (fix-mcp-inline-depth).
use std::sync::Arc;

use axum::http::HeaderMap;
use axum::routing::post;
use serde_json::{Value, json};

use super::writes::{Shared, write, write_api};
use super::{FULL, Server, server_with};
use crate::catalog::inline;

const AREA: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a1";
const PERSON: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a2";

async fn tasks() -> (Server, Shared) {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| {
        let ledger = shared.clone();
        write_api(resource, shared).route(
            "/tasks",
            post(
                move |headers: HeaderMap, axum::Json(body): axum::Json<Value>| {
                    write(ledger.clone(), headers, "POST", "/tasks".to_owned(), body)
                },
            ),
        )
    })
    .await;
    (server, ledger)
}

fn item(responsibles: Value) -> Value {
    json!([{ "operation_id": "tasks_task_register",
        "body": { "title": "Trocar lâmpada", "area_id": AREA, "responsibles": responsibles } }])
}

async fn preview(server: &Server, items: Value) -> (bool, Value) {
    let (error, text) = server
        .call_as(FULL, "preview_write", json!({ "items": items }))
        .await;
    (
        error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

#[tokio::test]
async fn a_bad_nested_enum_is_refused_at_preview_and_nothing_is_written() {
    let (server, ledger) = tasks().await;
    let (error, answer) = preview(&server, item(json!([{ "kind": "robot", "id": PERSON }]))).await;

    assert!(error, "{answer}");
    let text = answer.as_str().unwrap();
    assert!(text.starts_with("Item 0:"), "{text}");
    assert!(
        text.contains("responsibles"),
        "names the nested path: {text}"
    );
    let ledger = ledger.lock().unwrap();
    assert!(ledger.previews.is_empty(), "no confirmation created");
    assert_eq!(ledger.runs, 0);
}

#[tokio::test]
async fn a_missing_or_mistyped_nested_field_is_refused_at_preview() {
    let (server, ledger) = tasks().await;
    for bad in [
        json!([{ "kind": "member" }]),
        json!([{ "kind": "member", "id": 7 }]),
    ] {
        let (error, answer) = preview(&server, item(bad.clone())).await;
        assert!(error, "{bad} -> {answer}");
        assert!(answer.as_str().unwrap().starts_with("Item 0:"), "{answer}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
    assert_eq!(ledger.lock().unwrap().runs, 0);
}

#[tokio::test]
async fn a_valid_nested_value_still_previews_and_applies_unchanged() {
    let (server, ledger) = tasks().await;
    let nested = json!([{ "kind": "member", "id": PERSON }]);
    let (error, answer) = preview(&server, item(nested.clone())).await;
    assert!(!error, "{answer}");
    assert_eq!(
        ledger.lock().unwrap().runs,
        0,
        "preview alone writes nothing"
    );
    assert_eq!(answer["apply"]["items"][0]["method"], "POST");
    assert_eq!(answer["apply"]["items"][0]["path"], "/tasks");
    assert_eq!(answer["apply"]["items"][0]["body"]["responsibles"], nested);

    let (error, text) = server
        .call_as(FULL, "apply_confirmed", answer["apply"].clone())
        .await;
    assert!(!error, "{text}");
    assert_eq!(ledger.lock().unwrap().runs, 1);
}

fn schemas(value: Value) -> Value {
    json!({ "components": { "schemas": value } })
}

#[test]
fn plain_json_nesting_deeper_than_the_hop_bound_is_never_cut() {
    let mut leaf = json!({ "type": "string", "enum": ["a", "b"] });
    for _ in 0..24 {
        leaf = json!({ "type": "object", "properties": { "x": leaf } });
    }
    let doc = schemas(json!({ "Body": leaf.clone() }));

    assert_eq!(
        inline(&doc, &json!({ "$ref": "#/components/schemas/Body" }), 0),
        leaf
    );
}

#[test]
fn a_two_schema_cycle_terminates_and_a_missing_ref_becomes_an_empty_node() {
    let doc = schemas(json!({
        "A": { "type": "object", "properties": { "b": { "$ref": "#/components/schemas/B" } } },
        "B": { "type": "object", "properties": { "a": { "$ref": "#/components/schemas/A" },
                                                 "gone": { "$ref": "#/components/schemas/Nope" } } },
    }));

    let out = inline(&doc, &json!({ "$ref": "#/components/schemas/A" }), 0);

    assert_eq!(out["properties"]["b"]["properties"]["a"], json!({}));
    assert!(
        out["properties"]["b"]["properties"]["gone"].is_null()
            || out["properties"]["b"]["properties"]["gone"] == json!({})
    );
    assert!(out.to_string().len() < 400);
}

// ---- fix-mcp-preview-unknown-fields -------------------------------------------------------

use crate::catalog::Catalog;
use crate::generic::validate;

const ID: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b1";
const ID2: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000b2";

fn realistic_bodies() -> Vec<(&'static str, Value)> {
    let address = json!({ "street": "Rua A", "number": "10", "complement": null, "district": "Centro",
        "city": "Marília", "city_code": "3529005", "state": "SP", "zip": "17500000" });
    vec![
        (
            "finance_account_register",
            json!({ "name": "Banco A", "kind": "checking",
            "opening_balance": 0, "opening_on": "2026-01-01",
            "bank": { "bank_code": "001", "branch": "1234", "number": "99-1" } }),
        ),
        (
            "finance_account_register",
            json!({ "name": "Caixa", "kind": "cash",
            "opening_balance": 5000, "opening_on": "2026-01-01", "bank": null }),
        ),
        (
            "finance_contract_register",
            json!({ "kind": "sale", "partner_id": ID, "product_id": ID2,
            "quantity": 1000, "pricing": "fixed", "price_per_sack": 12000, "premium": null,
            "payment_modality": "term", "payment_term_days": 30, "payment_due_on": null,
            "delivery_from": "2026-12-01", "delivery_until": "2026-12-31",
            "harvest_id": null, "number": null, "notes": null,
            "additional_buyer_ids": [ID2],
            "barter": { "input_purchase_ids": [ID] },
            "brokerage": { "broker_id": ID, "due_on": "2027-01-10", "rate": { "kind": "percent", "value": "1.5" } },
            "quality_items": [
                { "name": "Umidade", "limit": { "kind": "max", "value": "14", "unit": "%", "text": null, "allowed": null } },
                { "name": "Avariados", "limit": { "kind": "text", "text": "até 8%" } } ] }),
        ),
        (
            "staff_employee_register",
            json!({ "partner_id": ID, "kind": "registered", "job_title": "Operador",
            "admitted_on": "2026-02-01", "pay_day": 5, "salary": 300000, "salary_category_id": null,
            "user_id": null, "notes": null }),
        ),
        (
            "fiscal_profile_update",
            json!({ "legal_name": "Fazenda Boa Ltda", "trade_name": null,
            "state_registration": "123", "tax_regime": "simples", "series": 1, "next_number": 10,
            "address": address.clone() }),
        ),
        (
            "finance_freight_register",
            json!({ "terms": "cif", "carrier_id": null, "company_pays": true,
            "informed_value": null, "ticket_id": ID,
            "payment": { "method": "pix", "rate": 100, "measure": null, "due_on": "2026-12-10" } }),
        ),
        (
            "finance_input_purchase_register",
            json!({ "supplier_id": ID, "category_id": ID2,
            "purchased_on": "2026-11-01", "invoice_number": null,
            "items": [{ "product_id": ID, "quantity": 10, "cost": 500 }, { "product_id": ID2, "quantity": 1, "cost": 90 }],
            "installments": [{ "amount": 5090, "due_on": "2026-12-01" }],
            "paid_from": { "account_id": ID, "settled_on": "2026-11-02" } }),
        ),
        (
            "inventory_movement_register",
            json!({ "kind": "transfer", "direction": null,
            "lines": [{ "product_id": ID, "quantity": 5, "owner_id": ID2, "company_id": null,
                "cost": null, "harvest_id": null }],
            "counterparty_id": null, "occurred_at": "2026-11-05T10:00:00Z", "reason": null,
            "transfer_purpose": "correction", "confirm_negative_balance": false, "used_in_harvest_id": null }),
        ),
        (
            "tasks_observation_register",
            json!({ "text": "Vazamento", "point": null, "date": "2026-11-05",
            "situation": "moderate", "sector_id": null, "task_id": null,
            "action": { "title": "Consertar", "priority": "high", "deadline": null,
                "responsibles": [{ "kind": "member", "id": ID }, { "kind": "employee", "id": ID2 }],
                "responsible_ids": [ID] } }),
        ),
        (
            "party_partner_register",
            json!({ "name": "Produtor X", "document": "12345678909",
            "types": ["producer", "supplier"], "phone": null, "state_registration": null,
            "address": address.clone(),
            "phones": [{ "phone": "+5514977776666", "is_main": true, "label": null },
                       { "phone": "+551432221111", "is_main": false, "label": "Casa" }] }),
        ),
        (
            "finance_purchase_register",
            json!({ "producer_id": ID, "product_id": ID2, "quantity": 100,
            "purchased_on": "2026-11-01", "harvest_id": null, "confirm_negative_balance": false,
            "contract": { "contract_id": ID, "board_price_id": null }, "spot_price": null,
            "installments": [{ "amount": 1000, "due_on": "2026-12-01" }], "withholding_tax_ids": [ID] }),
        ),
        (
            "tasks_task_register",
            json!({ "title": "Trocar lâmpada", "area_id": ID, "deadline": null,
            "description": null, "notes": "urgente", "priority": "low", "requester_id": null,
            "sector_id": ID2, "responsible_ids": [ID],
            "responsibles": [{ "kind": "member", "id": ID }] }),
        ),
        (
            "weighing_ticket_register",
            json!({ "external_id": "T-1", "direction": "in", "scale_id": ID,
            "scale_code": "B1", "first_weighing_at": "2026-11-05T10:00:00Z",
            "second_weighing_at": "2026-11-05T10:20:00Z", "gross_weight_kg": 30000, "tare_weight_kg": 12000,
            "event_id": null, "third_party": false, "tractor_plate": "ABC1D23",
            "trailer_plates": ["DEF4G56"],
            "product": { "name": "Soja", "external_id": null },
            "participants": [{ "partner_type": "producer", "name": "X", "external_id": null }],
            "discounts": [{ "weight_kg": "300", "name": "Umidade", "measured_value": "15",
                "discount_percentage": null, "external_id": null }] }),
        ),
    ]
}

#[test]
fn realistic_bodies_of_a_dozen_writes_are_not_falsely_refused() {
    let catalog = Catalog::embedded().unwrap();
    let bodies = realistic_bodies();
    let modules: std::collections::BTreeSet<_> = bodies
        .iter()
        .map(|(id, _)| {
            catalog
                .get(id)
                .unwrap_or_else(|| panic!("{id}"))
                .module
                .clone()
        })
        .collect();
    assert!(bodies.len() >= 12 && modules.len() >= 7, "{modules:?}");
    for (id, body) in &bodies {
        let schema = catalog.get(id).unwrap().body.as_ref().unwrap();
        assert_eq!(validate(schema, body, "body"), Ok(()), "{id}");
    }
}

fn add_unknown(body: &Value, at: &[&str]) -> Value {
    let mut out = body.clone();
    let mut node = &mut out;
    for step in at {
        node = match step.parse::<usize>() {
            Ok(index) => &mut node[index],
            Err(_) => &mut node[*step],
        };
    }
    node["cargo"] = json!("x");
    out
}

#[test]
fn an_unknown_field_is_refused_at_top_nested_object_and_array_item_naming_field_and_path() {
    let catalog = Catalog::embedded().unwrap();
    let bodies = realistic_bodies();
    let of = |id: &str| bodies.iter().find(|(i, _)| *i == id).unwrap().1.clone();
    let check = |id: &str, at: &[&str], path: &str| {
        let schema = catalog.get(id).unwrap().body.as_ref().unwrap();
        let bad = add_unknown(&of(id), at);
        assert_eq!(
            validate(schema, &bad, "body"),
            Err(format!("{path}: campo desconhecido cargo.")),
            "{id}"
        );
    };
    check("tasks_task_register", &[], "body");
    check(
        "tasks_task_register",
        &["responsibles", "0"],
        "body.responsibles[0]",
    );
    check(
        "finance_input_purchase_register",
        &["items", "1"],
        "body.items[1]",
    );
    check("party_partner_register", &["phones", "1"], "body.phones[1]");
    // A container that is itself optional (oneOf [object, null]) names the field and path too.
    check(
        "tasks_observation_register",
        &["action", "responsibles", "1"],
        "body.action.responsibles[1]",
    );
    check(
        "finance_contract_register",
        &["brokerage", "rate"],
        "body.brokerage.rate",
    );
    check(
        "finance_input_purchase_register",
        &["paid_from"],
        "body.paid_from",
    );
    check("finance_account_register", &["bank"], "body.bank");
    check("fiscal_profile_update", &["address"], "body.address");
    // A scalar where a nullable object is expected, and a union of two object options, keep the
    // generic message (no single object option to blame).
    let schema = catalog
        .get("tasks_observation_register")
        .unwrap()
        .body
        .as_ref()
        .unwrap();
    let mut scalar = of("tasks_observation_register");
    scalar["action"] = json!(5);
    assert_eq!(
        validate(schema, &scalar, "body"),
        Err("body.action: valor inválido.".to_owned())
    );
    let two = json!({ "oneOf": [
        { "type": "object", "additionalProperties": false, "properties": { "a": { "type": "string" } } },
        { "type": "object", "additionalProperties": false, "properties": { "b": { "type": "string" } } },
    ] });
    assert_eq!(
        validate(&two, &json!({ "c": "x" }), "body"),
        Err("body: valor inválido.".to_owned())
    );
    assert!(validate(&two, &json!({ "b": "x" }), "body").is_ok());
    // a very long unknown name is echoed cut
    let long = "x".repeat(500);
    let mut body = of("tasks_task_register");
    body[long.as_str()] = json!(1);
    let message = validate(
        catalog
            .get("tasks_task_register")
            .unwrap()
            .body
            .as_ref()
            .unwrap(),
        &body,
        "body",
    )
    .unwrap_err();
    assert!(message.len() < 200 && message.contains('…'), "{message}");
}

#[tokio::test]
async fn an_unknown_field_at_top_nested_and_in_an_array_item_never_reaches_a_confirmation() {
    let (server, ledger) = tasks().await;
    let base = |extra: Value| {
        let mut body = json!({ "title": "T", "area_id": AREA,
            "responsibles": [{ "kind": "member", "id": PERSON }] });
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        json!([{ "operation_id": "tasks_task_register", "body": body }])
    };
    let cases = [
        (
            base(json!({ "cargo": 1 })),
            "body: campo desconhecido cargo.",
        ),
        (
            base(json!({ "responsibles": [{ "kind": "member", "id": PERSON, "cargo": "x" }] })),
            "body.responsibles[0]: campo desconhecido cargo.",
        ),
    ];
    for (items, message) in cases {
        let (error, answer) = preview(&server, items).await;
        assert!(error, "{answer}");
        assert!(answer.as_str().unwrap().starts_with("Item 0:"), "{answer}");
        assert!(answer.as_str().unwrap().contains(message), "{answer}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
    assert_eq!(ledger.lock().unwrap().runs, 0);

    let (error, answer) = preview(&server, base(json!({ "notes": null, "priority": "low" }))).await;
    assert!(!error, "{answer}");
    let (error, text) = server
        .call_as(FULL, "apply_confirmed", answer["apply"].clone())
        .await;
    assert!(!error, "{text}");
    assert_eq!(ledger.lock().unwrap().runs, 1);
}
