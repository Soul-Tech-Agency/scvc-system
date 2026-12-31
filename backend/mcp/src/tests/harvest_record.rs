//! A colheita's two confirmations: only the preview sets their flags, beside the warning it shows.
//! The API is faked.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};
use crate::harvest_record::{REGISTER, UPDATE};

const SAVED: &str = "0190a8a8-7b1c-7c3e-8f00-000000000250";
const PLANTING: &str = "0190a8a8-7b1c-7c3e-8f00-000000000251";
const REPEATED: &str = "O ticket 4521 já está em outra colheita: 10/03/2026, Talhão A, 30.000 kg de peso líquido. Confirme para salvar assim mesmo.";
const HEAVY: &str = "Confirme o peso líquido: é de 60.000 kg ou mais. Esta colheita tem 60.000 kg.";

type Sent = Arc<Mutex<Vec<Value>>>;

fn saved() -> Value {
    json!({
        "id": SAVED, "planting_id": PLANTING, "field_name": "Talhão A",
        "harvested_on": "2026-03-10", "net_grams": 30_000_000, "final_grams": 28_500_000,
        "ticket_code": "4521", "destination_id": null, "notes": null,
    })
}

async fn server() -> (super::Server, Sent) {
    let sent = Sent::default();
    let (creates, updates) = (sent.clone(), sent.clone());
    let list = |Query(query): Query<HashMap<String, String>>| async move {
        match query.get("ticket_code").map(String::as_str) {
            Some("fora & do ar") => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            Some("4521") => {
                Json(json!({ "data": [saved()], "meta": { "page": 1, "per_page": 2, "total": 1 } }))
                    .into_response()
            }
            _ => Json(json!({ "data": [], "meta": { "page": 1, "per_page": 2, "total": 0 } }))
                .into_response(),
        }
    };
    let server = server_with(move |resource| {
        write_api(resource, Shared::default())
            .route(
                "/harvest-records",
                get(list).post(move |Json(body): Json<Value>| {
                    let sent = creates.clone();
                    async move {
                        sent.lock().unwrap().push(body);
                        (StatusCode::CREATED, Json(json!({ "data": saved() })))
                    }
                }),
            )
            .route(
                "/harvest-records/{id}",
                get(|| async { Json(json!({ "data": saved() })) }).patch(
                    move |Json(body): Json<Value>| {
                        let sent = updates.clone();
                        async move {
                            sent.lock().unwrap().push(body);
                            Json(json!({ "data": saved() }))
                        }
                    },
                ),
            )
    })
    .await;
    (server, sent)
}

async fn call(server: &super::Server, tool: &str, arguments: Value) -> Value {
    let (is_error, text) = server.call_as(FULL, tool, arguments).await;
    assert!(!is_error, "{text}");
    serde_json::from_str(&text).unwrap()
}

/// The lines of each item, without the company's, and the bodies sent once confirmed.
async fn confirmed(items: Vec<Value>) -> (Vec<Vec<String>>, Vec<Value>) {
    let (server, sent) = server().await;
    let shown = call(
        &server,
        "preview_write",
        json!({ "company_id": COMPANY, "items": items }),
    )
    .await;
    let lines = shown["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            item["lines"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .filter(|line| !line.starts_with("Empresa: "))
                .map(str::to_owned)
                .collect()
        })
        .collect();
    assert!(sent.lock().unwrap().is_empty());
    call(&server, "apply_confirmed", shown["apply"].clone()).await;
    let bodies = sent.lock().unwrap().clone();
    (lines, bodies)
}

fn register(net_grams: i64, ticket_code: &str) -> Value {
    json!({ "operation_id": REGISTER, "body": {
        "planting_id": PLANTING, "harvested_on": "2026-03-11", "net_grams": net_grams,
        "final_grams": 28_500_000, "ticket_code": ticket_code,
        "weight_confirmed": true, "ticket_code_confirmed": true,
    } })
}

fn update(body: Value) -> Value {
    json!({ "operation_id": UPDATE, "path_params": { "id": SAVED }, "body": body })
}

fn flags(body: &Value) -> (bool, bool) {
    (
        body["weight_confirmed"] == true,
        body["ticket_code_confirmed"] == true,
    )
}

#[tokio::test]
async fn the_flags_the_model_sends_are_dropped_when_there_is_nothing_to_confirm() {
    let (lines, bodies) = confirmed(vec![register(59_999_999, "9000")]).await;

    assert!(lines[0].is_empty(), "{lines:?}");
    assert!(bodies[0].get("weight_confirmed").is_none());
    assert!(bodies[0].get("ticket_code_confirmed").is_none());
}

#[tokio::test]
async fn each_warning_is_shown_and_sets_only_its_own_flag() {
    for (item, warnings, expected) in [
        (register(60_000_000, "9000"), vec![HEAVY], (true, false)),
        (register(30_000_000, "4521"), vec![REPEATED], (false, true)),
        (
            register(60_000_000, "4521"),
            vec![HEAVY, REPEATED],
            (true, true),
        ),
    ] {
        let (lines, bodies) = confirmed(vec![item]).await;

        assert_eq!(lines[0], warnings);
        assert_eq!(flags(&bodies[0]), expected);
    }
}

#[tokio::test]
async fn a_weight_above_the_limit_is_left_to_the_api_to_refuse() {
    let (lines, bodies) = confirmed(vec![register(100_000_001, "9000")]).await;

    assert!(lines[0].is_empty(), "{lines:?}");
    assert_eq!(flags(&bodies[0]), (false, false));
}

#[tokio::test]
async fn an_update_confirms_only_what_it_changes() {
    let kept = json!({
        "ticket_code": " 4521 ", "net_grams": 30_000_000,
        "weight_confirmed": true, "ticket_code_confirmed": true,
    });
    let heavier = json!({ "net_grams": 60_000_000 });

    let (lines, bodies) = confirmed(vec![update(kept)]).await;
    assert!(lines[0].is_empty(), "{lines:?}");
    assert_eq!(flags(&bodies[0]), (false, false));

    let (lines, bodies) = confirmed(vec![update(heavier)]).await;
    assert_eq!(lines[0], [HEAVY]);
    assert_eq!(flags(&bodies[0]), (true, false));
}

#[tokio::test]
async fn a_load_split_between_two_colheitas_of_one_preview_warns_on_the_second() {
    let (lines, bodies) = confirmed(vec![
        register(30_000_000, "T-1"),
        register(20_000_000, "t-1"),
    ])
    .await;

    assert!(lines[0].is_empty(), "{lines:?}");
    assert_eq!(
        lines[1],
        [
            "O ticket t-1 já está em outra colheita: nesta mesma prévia. Confirme para salvar assim mesmo."
        ]
    );
    assert_eq!(flags(&bodies[0]), (false, false));
    assert_eq!(flags(&bodies[1]), (false, true));
}

#[tokio::test]
async fn a_code_that_cannot_be_checked_is_said_and_not_confirmed() {
    let (lines, bodies) = confirmed(vec![register(30_000_000, "fora & do ar")]).await;

    assert_eq!(
        lines[0],
        [
            "Não foi possível conferir se o ticket fora & do ar já está em outra colheita. Se estiver, esta não será salva."
        ]
    );
    assert_eq!(flags(&bodies[0]), (false, false));
}

#[test]
fn the_weight_limits_are_the_apis() {
    let api = include_str!("../../../crates/farming/src/enterprise/entities/harvest_record.rs");
    let preview = include_str!("../harvest_record.rs");
    let limit = |source: &str, name: &str| -> String {
        let declaration = format!("const {name}: i64 = ");
        source
            .lines()
            .find_map(|line| line.strip_prefix(&declaration))
            .unwrap_or_else(|| panic!("{name} is not declared"))
            .to_owned()
    };

    for name in ["CONFIRM_FROM_NET_GRAMS", "MAX_NET_GRAMS"] {
        assert_eq!(limit(preview, name), limit(api, name), "{name}");
    }
}
