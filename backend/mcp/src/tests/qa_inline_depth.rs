//! QA: nested write values are validated at preview (fix-mcp-inline-depth).
use std::sync::Arc;

use axum::http::HeaderMap;
use axum::routing::post;
use serde_json::{Value, json};

use super::writes::{Shared, write, write_api};
use super::{FULL, Server, server_with};
use crate::catalog::{MAX_REF_DEPTH, inline};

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
    for _ in 0..(MAX_REF_DEPTH * 3) {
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
