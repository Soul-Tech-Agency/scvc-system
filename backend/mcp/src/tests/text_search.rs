//! A searched list leaves out the items whose match is only in a text shown as "[funcionário]".

use axum::Router;
use axum::extract::Query;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::writes::{Shared, write_api};
use super::{EMPLOYEE, FULL, TOKEN, WRITER, server_over};
use crate::api::{NO_ANSWER, TIMEOUT};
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

pub(super) fn page_of(data: Vec<Value>, query: &HashMap<String, String>) -> Json<Value> {
    let number = |key: &str, default: usize| query.get(key).map_or(default, |n| n.parse().unwrap());
    let (page, per_page) = (number("page", 1), number("per_page", 20));
    let total = data.len();
    let data: Vec<Value> = data
        .into_iter()
        .skip((page - 1) * per_page)
        .take(per_page)
        .collect();
    Json(
        json!({ "data": data, "meta": { "page": page, "per_page": per_page, "total": total,
        "totals": { "open_amount": 12345 } } }),
    )
}

async fn search(server: &super::Server, query: Value) -> (bool, String) {
    server
        .call_as(
            FULL,
            "read",
            json!({ "operation_id": "finance_title_list", "query": query }),
        )
        .await
}

async fn server() -> super::Server {
    server_of(titles(), Reads::default()).await
}

type Reads = Arc<Mutex<Vec<(usize, usize)>>>;

async fn server_of(titles: Vec<Value>, reads: Reads) -> super::Server {
    server_slow(titles, reads, Duration::ZERO, TIMEOUT).await
}

async fn server_slow(
    titles: Vec<Value>,
    reads: Reads,
    delay: Duration,
    search_time: Duration,
) -> super::Server {
    let fake = move |resource| {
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
                get(
                    move |Query(query): Query<HashMap<String, String>>| async move {
                        let number = |key: &str| query.get(key).map_or(0, |n| n.parse().unwrap());
                        reads
                            .lock()
                            .unwrap()
                            .push((number("page"), number("per_page")));
                        tokio::time::sleep(delay).await;
                        let term = query.get("q").cloned().unwrap_or_default().to_lowercase();
                        let data: Vec<Value> = titles
                            .into_iter()
                            .filter(|title| {
                                let wanted = query.get("payroll").map(|wanted| wanted == "true");
                                wanted.is_none_or(|wanted| (title["payroll"] == true) == wanted)
                                    && title["description"]
                                        .as_str()
                                        .unwrap()
                                        .to_lowercase()
                                        .contains(&term)
                            })
                            .collect();
                        page_of(data, &query)
                    },
                ),
            )
            .fallback_service(write_api(resource, Shared::default()))
    };
    server_over(fake, |state| state.search_time = search_time).await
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
    drop_hidden_matches(operation_id, &[term], &mut body, &employees);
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
    let bill =
        json!([{ "kind": "card_bill", "description": null, "card_name": format!("Visa {NAME}") }]);
    assert_eq!(left("finance_payable_list", "visa", bill.clone()), 1);
    assert_eq!(left("finance_payable_list", "silva", bill), 0);
    let names = json!([NAME, "Loja do Silva"]);
    assert_eq!(left("procurement_quote_store_names", "silva", names), 1);
    let manual = json!([{ "scale_code": "A2", "product_name": "Milho",
        "participants": [{ "partner_type": "driver", "name": null, "partner_id": EMPLOYEE,
            "partner_name": NAME }] }]);
    assert_eq!(left("weighing_ticket_list", "jose", manual.clone()), 0);
    assert_eq!(left("weighing_ticket_list", "milho", manual), 1);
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

fn many(description: &str, count: usize) -> Vec<Value> {
    (0..count)
        .map(|at| {
            json!({ "id": format!("0190a8a8-7b1c-7c3e-8f01-{at:012}"), "origin": "manual",
                "description": description, "partner_id": "p1", "partner_name": "Produtor" })
        })
        .collect()
}

#[tokio::test]
async fn the_pages_of_a_search_are_cut_after_the_filters() {
    let server = server().await;
    let titles = titles();
    for (page, expected, has_more) in [(1, Some(1), true), (2, Some(4), false), (3, None, false)] {
        let (is_error, text) = search(
            &server,
            json!({ "q": "silva", "per_page": 1, "page": page }),
        )
        .await;
        assert!(!is_error, "{text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        let ids: Vec<&Value> = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|title| &title["id"])
            .collect();
        let expected: Vec<&Value> = expected
            .iter()
            .map(|at: &usize| &titles[*at]["id"])
            .collect();
        assert_eq!(ids, expected, "{page}");
        assert_eq!(
            body["meta"],
            json!({ "page": page, "per_page": 1, "has_more": has_more })
        );
    }
    for query in [
        json!({ "q": "silva", "per_page": 101 }),
        json!({ "q": "silva", "page": 0 }),
    ] {
        assert!(search(&server, query).await.0);
    }
}

#[tokio::test]
async fn a_search_with_only_hidden_matches_answers_like_one_with_none() {
    let server = server().await;
    for paging in [json!({}), json!({ "per_page": 1 }), json!({ "page": 2 })] {
        let with = |term: &str| {
            let mut query = paging.clone();
            query["q"] = json!(term);
            query
        };
        let hidden = search(&server, with("jos")).await;
        assert!(!hidden.0, "{}", hidden.1);
        assert_eq!(hidden, search(&server, with("nada disso")).await);
    }
}

#[tokio::test]
async fn a_search_reads_the_list_at_most_five_times() {
    let reads = Reads::default();
    let mut titles = many(&format!("Vale de {NAME}"), 450);
    titles.extend(many("Frete Silva", 1));
    let server = server_of(titles.clone(), reads.clone()).await;
    let (is_error, text) = search(&server, json!({ "q": "silva" })).await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
    assert_eq!(
        *reads.lock().unwrap(),
        (1..=5).map(|page| (page, 100)).collect::<Vec<_>>()
    );

    let reads = Reads::default();
    titles.extend(many(&format!("Vale de {NAME}"), 100));
    let server = server_of(titles, reads.clone()).await;
    let (is_error, text) = search(&server, json!({ "q": "silva" })).await;
    assert!(is_error);
    assert!(text.contains("Refine a busca."), "{text}");
    assert_eq!(reads.lock().unwrap().len(), 5);

    let reads = Reads::default();
    let server = server_of(many("Frete Silva", 600), reads.clone()).await;
    let (is_error, text) = search(&server, json!({ "q": "silva", "page": 5 })).await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["data"].as_array().unwrap().len(), 20);
    assert_eq!(body["meta"]["has_more"], true);
    assert_eq!(reads.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_page_the_last_read_fills_comes_and_says_there_is_more() {
    let server = server_of(many("Frete Silva", 501), Reads::default()).await;
    let page = |page: usize| json!({ "q": "silva", "per_page": 100, "page": page });

    let (is_error, text) = search(&server, page(5)).await;

    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["data"].as_array().unwrap().len(), 100);
    assert_eq!(
        body["meta"],
        json!({ "page": 5, "per_page": 100, "has_more": true })
    );
    let (is_error, text) = search(&server, page(6)).await;
    assert!(is_error);
    assert!(text.contains("Refine a busca."), "{text}");
}

#[tokio::test]
async fn a_search_over_the_answer_limit_reads_smaller_pages() {
    let reads = Reads::default();
    let long = format!("Frete Silva {}", "x".repeat(15_000));
    let server = server_of(many(&long, 100), reads.clone()).await;
    let (is_error, text) = search(&server, json!({ "q": "silva", "per_page": 5 })).await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["data"].as_array().unwrap().len(), 5);
    assert_eq!(*reads.lock().unwrap(), [(1, 100), (1, 20)]);

    let long = format!("Frete Silva {}", "x".repeat(60_000));
    let server = server_of(many(&long, 100), Reads::default()).await;
    let (is_error, text) = search(&server, json!({ "q": "silva", "per_page": 5 })).await;
    assert!(is_error);
    assert!(text.contains("Refine a busca."), "{text}");
}

#[tokio::test]
async fn a_title_search_asks_for_no_payroll_title() {
    let mut titles = many("Frete Silva", 600);
    titles
        .iter_mut()
        .for_each(|title| title["payroll"] = json!(true));
    let shown = many("Frete Silva", 601).pop().unwrap();
    titles.push(shown.clone());
    for token in [TOKEN, WRITER, FULL] {
        let reads = Reads::default();
        let server = server_of(titles.clone(), reads.clone()).await;
        for query in [
            json!({ "q": "silva" }),
            json!({ "q": "silva", "payroll": false }),
            json!({ "q": "silva", "payroll": null }),
        ] {
            reads.lock().unwrap().clear();
            let (is_error, text) = server
                .call_as(
                    token,
                    "read",
                    json!({ "operation_id": "finance_title_list", "query": query }),
                )
                .await;
            assert!(!is_error, "{text}");
            let body: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(body["data"].as_array().unwrap().len(), 1, "{query}");
            assert_eq!(body["data"][0]["id"], shown["id"]);
            assert_eq!(reads.lock().unwrap().len(), 1);
        }
    }
}

#[tokio::test]
async fn a_search_in_contas_a_pagar_asks_for_no_payroll_title() {
    let server = server_over(
        |resource| {
            Router::new()
                .route(
                    "/assistant/employees",
                    get(|| async {
                        Json(json!({
                            "data": [], "payroll_record_ids": [], "payroll_category_ids": [],
                        }))
                    }),
                )
                .route(
                    "/payables",
                    get(|Query(query): Query<HashMap<String, String>>| async move {
                        assert_eq!(query.get("payroll").map(String::as_str), Some("false"));
                        let title = json!({ "id": "t1", "description": "Frete Silva" });
                        page_of(
                            vec![json!({ "type": "title", "bill": null, "title": title })],
                            &query,
                        )
                    }),
                )
                .fallback_service(write_api(resource, Shared::default()))
        },
        |_| {},
    )
    .await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, text) = server
            .call_as(
                token,
                "read",
                json!({ "operation_id": "finance_payable_list", "query": { "q": "silva" } }),
            )
            .await;
        assert!(!is_error, "{text}");
        assert!(text.contains("Frete Silva"), "{text}");
    }
}

#[tokio::test]
async fn the_reads_of_a_search_share_one_deadline() {
    let reads = Reads::default();
    let server = server_slow(
        many(&format!("Vale de {NAME}"), 450),
        reads.clone(),
        Duration::from_millis(400),
        Duration::from_secs(1),
    )
    .await;
    let (is_error, text) = search(&server, json!({ "q": "silva" })).await;
    assert!(is_error);
    assert!(text.contains(NO_ANSWER), "{text}");
    assert!((1..5).contains(&reads.lock().unwrap().len()));
}
