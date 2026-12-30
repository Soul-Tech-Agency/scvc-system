//! A corrected gross weight: only the preview confirms it, beside the warning it shows.
//! The API is faked.

use std::sync::{Arc, Mutex};

use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};
use crate::ticket_weight::UPDATE;

const TICKET: &str = "0190a8a8-7b1c-7c3e-8f00-000000000260";

async fn call(server: &super::Server, tool: &str, arguments: Value) -> Value {
    let (is_error, text) = server.call_as(FULL, tool, arguments).await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

/// The preview's lines about the weight, and the body sent once confirmed.
async fn confirmed(saved_kg: i64, body: Value) -> (Vec<String>, Value) {
    let sent: Arc<Mutex<Vec<Value>>> = Arc::default();
    let updates = sent.clone();
    let ticket = json!({ "data": {
        "id": TICKET, "scale_code": "1234", "gross_weight_kg": saved_kg,
    } });
    let answer = ticket.clone();
    let server = server_with(move |resource| {
        write_api(resource, Shared::default()).route(
            "/tickets/{id}",
            get(move || {
                let ticket = ticket.clone();
                async move { Json(ticket) }
            })
            .patch(move |Json(body): Json<Value>| {
                let (sent, answer) = (updates.clone(), answer.clone());
                async move {
                    sent.lock().unwrap().push(body);
                    Json(answer)
                }
            }),
        )
    })
    .await;
    let shown = call(
        &server,
        "preview_write",
        json!({ "company_id": COMPANY, "items": [
            { "operation_id": UPDATE, "path_params": { "id": TICKET }, "body": body },
        ] }),
    )
    .await;
    let lines = shown["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| line.contains("peso bruto"))
        .map(str::to_owned)
        .collect();
    assert!(sent.lock().unwrap().is_empty());
    call(&server, "apply_confirmed", shown["apply"].clone()).await;
    let body = sent.lock().unwrap().remove(0);
    (lines, body)
}

#[tokio::test]
async fn a_new_weight_from_60_to_100_tonnes_is_confirmed_beside_its_warning() {
    for (kg, shown) in [(60_000, "60.000 kg"), (100_000, "100.000 kg")] {
        let (lines, body) = confirmed(
            33_000,
            json!({ "reason": "Peso errado", "gross_weight_kg": kg }),
        )
        .await;

        assert_eq!(
            lines,
            [format!(
                "Confirme o peso bruto: é de 60.000 kg ou mais. O ticket fica com {shown}."
            )]
        );
        assert_eq!(body["weight_confirmed"], true);
    }
}

#[tokio::test]
async fn the_flag_the_model_sends_is_dropped_when_there_is_nothing_to_confirm() {
    for (saved_kg, kg) in [(33_000, 59_999), (33_000, 100_001), (120_000, 120_000)] {
        let (lines, body) = confirmed(
            saved_kg,
            json!({ "reason": "Peso errado", "gross_weight_kg": kg, "weight_confirmed": true }),
        )
        .await;

        assert!(lines.is_empty(), "{lines:?}");
        assert!(body.get("weight_confirmed").is_none(), "{body}");
    }
}
