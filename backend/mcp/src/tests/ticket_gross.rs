//! P-085: the preview of a ticket's correction shows the gross weight's
//! confirmation from 60.000 kg, and only then does the write carry
//! `weight_confirmed`.

use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const TICKET: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d1";
const ABOVE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d2";
const MANUAL: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d3";
const LINE: &str = "Confirmar o peso bruto de 62.300 kg? O peso bruto é de 60.000 kg ou mais. Confira se você não digitou um número a mais. O limite é 100.000 kg.";

type Sent = Arc<Mutex<Vec<Value>>>;

async fn server() -> (super::Server, Sent) {
    let sent = Sent::default();
    let patches = sent.clone();
    let server = server_with(move |resource| {
        write_api(resource, Shared::default()).route(
            "/tickets/{id}",
            get(|Path(id): Path<String>| async move {
                let gross = if id == ABOVE { 132_500 } else { 32_500 };
                Json(json!({ "data": {
                    "id": id, "origin": if id == MANUAL { "manual" } else { "scale" }, "gross_weight_kg": gross, "tare_weight_kg": 14_500, "tractor_plate": "ABC1D23",
                } }))
            })
            .patch(
                move |Path(id): Path<String>, Json(body): Json<Value>| async move {
                    patches.lock().unwrap().push(body);
                    Json(json!({ "data": { "id": id } }))
                },
            ),
        )
    })
    .await;
    (server, sent)
}

async fn preview(server: &super::Server, id: &str, change: Value) -> Value {
    let mut body = json!({ "reason": "Peso digitado errado" });
    for (field, value) in change.as_object().unwrap() {
        body[field] = value.clone();
    }
    let (error, answer) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": [{
                "operation_id": "weighing_ticket_update",
                "path_params": { "id": id },
                "body": body,
            }] }),
        )
        .await;
    assert!(!error, "{answer}");
    serde_json::from_str(&answer).unwrap()
}

fn shows_the_weight(answer: &Value) -> bool {
    answer["items"][0]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap().contains("Confirmar o peso bruto"))
}

#[tokio::test]
async fn a_heavy_gross_weight_shows_the_confirmation_and_its_write_carries_it() {
    let (server, sent) = server().await;
    let answer = preview(&server, TICKET, json!({ "gross_weight_kg": 62_300 })).await;
    let lines = answer["items"][0]["lines"].to_string();
    assert!(lines.contains(LINE), "{lines}");

    let (error, text) = server
        .call_as(FULL, "apply_confirmed", answer["apply"].clone())
        .await;
    assert!(!error, "{text}");
    let sent = sent.lock().unwrap();
    assert_eq!(sent[0]["gross_weight_kg"], 62_300);
    assert_eq!(sent[0]["weight_confirmed"], true);
}

#[tokio::test]
async fn the_limits_are_inclusive_and_the_models_flag_is_dropped_outside_them() {
    let (server, _) = server().await;
    for (gross, confirmed) in [(59_999, false), (60_000, true), (100_000, true)] {
        let answer = preview(
            &server,
            TICKET,
            json!({ "gross_weight_kg": gross, "weight_confirmed": true }),
        )
        .await;
        assert_eq!(shows_the_weight(&answer), confirmed, "{gross}: {answer}");
        let body = &answer["apply"]["items"][0]["body"];
        assert_eq!(body["weight_confirmed"] == true, confirmed, "{gross}");
        assert_eq!(body.get("weight_confirmed").is_some(), confirmed, "{gross}");
    }
}

#[tokio::test]
async fn a_correction_that_keeps_the_gross_weight_never_asks() {
    let (server, _) = server().await;
    for change in [
        json!({ "tractor_plate": "XYZ9A87", "weight_confirmed": true }),
        json!({ "tractor_plate": "XYZ9A87", "gross_weight_kg": 132_500 }),
    ] {
        let answer = preview(&server, ABOVE, change).await;
        assert!(!shows_the_weight(&answer), "{answer}");
        let body = &answer["apply"]["items"][0]["body"];
        assert!(body.get("weight_confirmed").is_none(), "{body}");
    }
}

#[tokio::test]
async fn a_changed_gross_weight_above_the_limit_blocks_the_preview() {
    let (server, sent) = server().await;
    let answer = preview(
        &server,
        TICKET,
        json!({ "gross_weight_kg": 100_001, "weight_confirmed": true }),
    )
    .await;
    assert_eq!(answer["items"][0]["ready"], false, "{answer}");
    assert!(answer["apply"].is_null(), "{answer}");
    let item = &answer["items"][0];
    assert_eq!(item["check"]["code"], "invalid");
    assert_eq!(
        item["check"]["message"],
        "O peso bruto não pode passar de 100.000 kg."
    );
    assert!(!shows_the_weight(&answer), "{answer}");
    assert!(sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_manual_ticket_asks_too_and_before_and_after_never_show_the_flag() {
    let (server, _) = server().await;
    for id in [TICKET, MANUAL] {
        let answer = preview(&server, id, json!({ "gross_weight_kg": 62_300 })).await;
        assert!(shows_the_weight(&answer), "{answer}");
        let item = &answer["items"][0];
        assert_eq!(item["before"]["gross_weight_kg"], 32_500);
        assert_eq!(item["after"]["gross_weight_kg"], 62_300);
        assert!(item["before"].get("weight_confirmed").is_none(), "{item}");
        assert!(item["after"].get("weight_confirmed").is_none(), "{item}");
        assert_eq!(
            answer["apply"]["items"][0]["body"]["weight_confirmed"],
            true
        );
    }
}
