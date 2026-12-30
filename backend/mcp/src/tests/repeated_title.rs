//! A new bill that looks repeated: only the preview sets the flag, beside the warning it shows. The
//! API is faked.

use std::collections::HashMap;

use axum::Router;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, FULL, server_with};

const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000260";
const OUTSIDE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000261";
const CATEGORY: &str = "0190a8a8-7b1c-7c3e-8f00-000000000262";
const CONFIRM: &str = "Confirme para salvar assim mesmo.";

fn listed(description: &str, amounts: &[(&str, i64)], status: &str) -> Value {
    json!({
        "id": CATEGORY, "kind": "payable", "partner_id": PARTNER, "description": description,
        "status": status,
        "installments": amounts
            .iter()
            .map(|(due_on, amount)| json!({ "due_on": due_on, "amount": amount }))
            .collect::<Vec<_>>(),
    })
}

/// The bill of another partner, to be reimbursed to the one asked for: the list brings it too.
fn to_reimburse() -> Value {
    let amounts = [("2026-04-10", 20_000), ("2026-05-10", 30_000)];
    let mut title = listed("De outra pessoa", &amounts, "open");
    title["partner_id"] = json!(CATEGORY);
    title
}

async fn titles(Query(query): Query<HashMap<String, String>>) -> Response {
    let day = &query["from"];
    match query["partner_id"].as_str() {
        PARTNER if query["kind"] == "payable" && query["to"] == *day => Json(json!({ "data": [
            listed("Energia de março", &[("2026-04-10", 20_000), ("2026-05-10", 30_000)], "open"),
            listed("Outro valor", &[("2026-04-10", 20_000)], "open"),
            listed("Parcela no mesmo dia", &[("2026-03-10", 25_000), ("2026-04-10", 25_000)], "open"),
            listed("Estornada", &[("2026-04-10", 50_000)], "reversed"),
            to_reimburse(),
        ], "meta": { "page": 1, "per_page": 100, "total": 5 } }))
        .into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn bill(partner: Option<&str>, amounts: &[(&str, i64)]) -> Value {
    let mut body = listed("Energia", amounts, "open");
    let fields = body.as_object_mut().unwrap();
    fields.remove("id");
    fields.remove("status");
    fields.insert("partner_id".to_owned(), json!(partner));
    fields.insert("category_id".to_owned(), json!(CATEGORY));
    fields.insert("confirm_duplicate".to_owned(), json!(true));
    json!({ "operation_id": "finance_title_register", "body": body })
}

/// The lines about repeated bills and the flag each item is sent with.
async fn previewed(items: Vec<Value>) -> Vec<(Vec<String>, bool)> {
    let server = server_with(|resource| {
        Router::new()
            .route("/titles", get(titles))
            .fallback_service(write_api(resource, Shared::default()))
    })
    .await;
    let (error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "company_id": COMPANY, "items": items }),
        )
        .await;
    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let lines = item["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|line| line.contains("conta igual"))
                .map(str::to_owned)
                .collect();
            (lines, item["after"]["confirm_duplicate"] == true)
        })
        .collect()
}

#[tokio::test]
async fn an_equal_bill_is_named_and_only_then_the_flag_goes() {
    let same = bill(Some(PARTNER), &[("2026-04-10", 50_000)]);
    let shown = previewed(vec![same]).await;
    assert_eq!(
        shown,
        [(
            vec![format!(
                "Já existe uma conta igual, do mesmo parceiro, com o mesmo valor e o mesmo vencimento: Energia de março de R$ 500,00, vencimento 10/04/2026. {CONFIRM}"
            )],
            true
        )]
    );
}

#[tokio::test]
async fn the_flag_the_model_sends_is_dropped_without_an_equal_bill() {
    let shown = previewed(vec![
        bill(Some(PARTNER), &[("2026-04-10", 50_001)]),
        bill(None, &[("2026-04-10", 50_000)]),
        bill(None, &[("2026-04-10", 50_000)]),
    ])
    .await;
    assert_eq!(shown, vec![(Vec::new(), false); 3]);
}

#[tokio::test]
async fn a_second_equal_bill_of_the_preview_warns_and_an_unread_list_goes_without_the_flag() {
    let new = || bill(Some(PARTNER), &[("2026-06-10", 70_000)]);
    let shown = previewed(vec![new(), new()]).await;
    assert_eq!(shown[0], (Vec::new(), false));
    assert!(shown[1].0[0].contains("nesta mesma prévia"), "{shown:?}");
    assert!(shown[1].1);

    let shown = previewed(vec![bill(Some(OUTSIDE), &[("2026-04-10", 50_000)])]).await;
    assert!(
        shown[0].0[0].starts_with("Não foi possível conferir"),
        "{shown:?}"
    );
    assert!(!shown[0].1);
}
