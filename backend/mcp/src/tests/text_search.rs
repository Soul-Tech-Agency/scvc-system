//! A searched list leaves out the items whose match is only in a text shown as "[funcionário]".

use axum::Router;
use axum::extract::Query;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};
use std::collections::HashMap;

use super::writes::{Shared, write_api};
use super::{EMPLOYEE, FULL, TOKEN, WRITER, server_with};
use crate::catalog::OPENAPI;
use crate::privacy::{Employees, drop_hidden_matches, searched_operations};

const NAME: &str = "José da Silva";
const CPF: &str = "111.444.777-35";

fn titles() -> Vec<Value> {
    [
        format!("Vale de {NAME}"),
        format!("Silva Transportes, com {NAME}"),
        format!("Acerto, CPF {CPF}"),
        "Energia".to_owned(),
        "Frete Silva".to_owned(),
    ]
    .iter()
    .enumerate()
    .map(|(at, description)| {
        json!({ "id": format!("0190a8a8-7b1c-7c3e-8f00-00000000009{at}"), "origin": "manual",
            "description": description, "partner_id": "p1", "partner_name": "Produtor" })
    })
    .collect()
}

async fn server() -> super::Server {
    server_with(|resource| {
        Router::new()
            .route(
                "/assistant/employees",
                get(|| async {
                    Json(json!({
                        "data": [{ "id": EMPLOYEE, "name": NAME, "document": "11144477735" }],
                        "payroll_record_ids": [], "payroll_category_ids": [],
                    }))
                }),
            )
            .route(
                "/titles",
                get(|Query(query): Query<HashMap<String, String>>| async move {
                    let term = query.get("q").cloned().unwrap_or_default().to_lowercase();
                    let data: Vec<Value> = titles()
                        .into_iter()
                        .filter(|title| {
                            title["description"]
                                .as_str()
                                .unwrap()
                                .to_lowercase()
                                .contains(&term)
                        })
                        .collect();
                    let total = data.len();
                    Json(json!({ "data": data, "meta": {
                        "page": 1, "per_page": 20, "total": total, "total_pages": 1 } }))
                }),
            )
            .fallback_service(write_api(resource, Shared::default()))
    })
    .await
}

#[tokio::test]
async fn a_search_leaves_out_what_matches_only_in_a_masked_text() {
    let server = server().await;
    for token in [TOKEN, WRITER, FULL] {
        for (query, expected) in [
            (json!({}), vec![0, 1, 2, 3, 4]),
            (json!({ "q": "silva" }), vec![1, 4]),
            (json!({ "q": "jos" }), vec![]),
            (json!({ "q": "vale" }), vec![0]),
            (json!({ "q": "vale de jo" }), vec![]),
            (json!({ "q": "111.444" }), vec![]),
            (json!({ "q": "acerto" }), vec![2]),
            (json!({ "q": "energia" }), vec![3]),
        ] {
            let (is_error, text) = server
                .call_as(
                    token,
                    "read",
                    json!({ "operation_id": "finance_title_list", "query": query }),
                )
                .await;
            assert!(!is_error, "{text}");
            assert!(!text.contains(NAME) && !text.contains(CPF), "{text}");
            let body: Value = serde_json::from_str(&text).unwrap();
            let ids: Vec<&str> = body["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|title| title["id"].as_str().unwrap())
                .collect();
            let all = titles();
            let expected: Vec<&str> = expected
                .iter()
                .map(|at| all[*at]["id"].as_str().unwrap())
                .collect();
            assert_eq!(ids, expected, "{token} {query}");
        }
    }
}

fn left(operation_id: &str, term: &str, items: Value) -> usize {
    let mut employees = Employees::default();
    employees.add(&[json!({ "id": EMPLOYEE, "name": NAME, "document": "11144477735" })]);
    let mut body = json!({ "data": items });
    drop_hidden_matches(
        operation_id,
        json!({ "search": term }).as_object().unwrap(),
        &mut body,
        &employees,
    );
    body["data"].as_array().unwrap().len()
}

#[test]
fn only_the_fields_searched_decide() {
    let partner = json!([{ "id": "p1", "types": ["producer"], "name": "Ana Lima",
        "document": "52998224725", "notes": format!("Indicada por {NAME}") }]);
    assert_eq!(left("party_partner_list", "529982", partner.clone()), 1);
    assert_eq!(left("party_partner_list", "9555", partner), 1);
    let request = json!([{ "number": 12, "item": format!("Botina de {NAME}"), "notes": "Silva" }]);
    let list = "procurement_purchase_request_list";
    assert_eq!(left(list, "12", request.clone()), 1);
    assert_eq!(left(list, "botina", request.clone()), 1);
    assert_eq!(left(list, "silva", request), 0);
    let names = json!([NAME, "Loja do Silva"]);
    assert_eq!(left("procurement_quote_store_names", "silva", names), 1);
    let ticket = json!([{ "scale_code": "A1",
        "participants": [{ "partner_type": "driver", "name": NAME }] }]);
    assert_eq!(left("weighing_ticket_list", "a1", ticket.clone()), 1);
    assert_eq!(left("weighing_ticket_list", "jose", ticket.clone()), 0);
    assert_eq!(left("weighing_ticket_list", "funcionario", ticket), 0);
}

#[test]
fn every_list_with_a_search_names_the_fields_it_looks_into() {
    let openapi: Value = serde_json::from_str(OPENAPI).unwrap();
    let mut found: Vec<&str> = openapi["paths"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|path| path.get("get"))
        .filter(|get| {
            get["parameters"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|parameter| {
                    parameter["in"] == "query"
                        && (parameter["name"] == "q" || parameter["name"] == "search")
                })
        })
        .map(|get| get["operationId"].as_str().unwrap())
        .collect();
    found.sort_unstable();
    assert_eq!(found, searched_operations());
}
