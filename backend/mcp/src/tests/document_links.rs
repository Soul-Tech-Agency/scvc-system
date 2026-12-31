//! The inter-company title of a payroll payment, and its settlements, come in
//! `payroll_record_ids` (ADR 0025). A document linked to one of them is left out of every list,
//! refused by the document get as an unknown one is, whatever else it is linked to, and so is one
//! whose links cannot all be read. The API leaves them out first; this is the second barrier.

use std::collections::HashSet;

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{FULL, Server, TOKEN, WRITER, fake_api, server_with};
use crate::privacy::{Employees, UNAVAILABLE};

const PAYROLL_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a1";
const PAYROLL_SETTLEMENT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a2";
const PLAIN_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a3";
const BY_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d1";
const BY_SETTLEMENT: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d2";
const BY_BOTH: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d3";
const PLAIN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d4";
const PAIR: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d5";
const TRIO: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d6";
const UNKNOWN: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000d7";
const READ: [&str; 3] = [PLAIN, PAIR, TRIO];
const LEFT_OUT: [&str; 3] = [BY_TITLE, BY_SETTLEMENT, BY_BOTH];
const FILE_NAME: &str = "cupom-2026-11-05-7.pdf";
const ORIGINAL_NAME: &str = "arquivo-inventado.pdf";
const DESCRIPTION: &str = "Acerto inventado de novembro";
const ESTABLISHMENT: &str = "Loja Inventada";

fn link(target: &str, title: &str, settlement: Option<&str>) -> Value {
    json!({
        "id": "0190a8a8-7b1c-7c3e-8f00-0000000000b1", "target": target, "title_id": title,
        "settlement_id": settlement, "settlement_reversed": false, "label": "Folha inventada",
        "title_kind": "payable", "linked_at": "2026-11-05T12:00:00Z",
        "linked_by": { "user_id": "0190a8a8-7b1c-7c3e-8f00-0000000000b2", "name": "Ana" },
    })
}

fn repeated(id: &str, file_name: &str, title: &str) -> Value {
    json!({
        "document_id": id, "reason": "same_file", "file_name": file_name,
        "targets": [{
            "target": "title", "id": title, "title_id": title, "label": "Conta inventada",
            "title_kind": "payable",
        }],
        "more_targets": 0,
    })
}

fn ordinary_repetition() -> Value {
    repeated(PLAIN, "cupom-2026-11-06-1.pdf", PLAIN_TITLE)
}

fn document(id: &str) -> Value {
    let duplicates = match id {
        PAIR => vec![repeated(BY_TITLE, FILE_NAME, PAYROLL_TITLE)],
        TRIO => vec![
            repeated(BY_TITLE, FILE_NAME, PAYROLL_TITLE),
            ordinary_repetition(),
        ],
        _ => vec![],
    };
    let links = match id {
        BY_TITLE => vec![link("title", PAYROLL_TITLE, None)],
        BY_SETTLEMENT => vec![link("settlement", PAYROLL_TITLE, Some(PAYROLL_SETTLEMENT))],
        BY_BOTH => vec![
            link("title", PLAIN_TITLE, None),
            link("title", PAYROLL_TITLE, None),
        ],
        _ => vec![link("title", PLAIN_TITLE, None)],
    };
    let (file_name, original_name, description, establishment) = if READ.contains(&id) {
        (
            "cupom-2026-11-06-1.pdf",
            "energia.pdf",
            "Energia",
            "Fornecedor",
        )
    } else {
        (FILE_NAME, ORIGINAL_NAME, DESCRIPTION, ESTABLISHMENT)
    };
    json!({
        "id": id, "type": "cupom", "file_name": file_name, "original_name": original_name,
        "captured_at": null, "version": 1, "description": description,
        "current_version": { "number": 1, "content_type": "application/pdf", "size_bytes": 1024 },
        "fields": { "establishment_name": establishment, "amount": 123_456 }, "fields_source": "manual",
        "locked_fields": [], "links_count": links.len(), "links": links,
        "warnings": { "divergence": null, "duplicates": duplicates },
        "fiscal_invoice_id": null, "signature": null,
    })
}

async fn server() -> Server {
    server_with(api).await
}

fn api(resource: String) -> Router {
    Router::new()
        .route(
            "/assistant/employees",
            get(|| async {
                Json(json!({
                    "data": [], "payroll_record_ids": [PAYROLL_TITLE, PAYROLL_SETTLEMENT],
                    "payroll_category_ids": [],
                }))
            }),
        )
        .route(
            "/documents",
            get(|| async {
                let documents = [BY_TITLE, BY_SETTLEMENT, BY_BOTH, PLAIN, PAIR, TRIO].map(document);
                Json(json!({
                    "data": documents,
                    "meta": { "page": 1, "per_page": 20, "total": 6 },
                }))
            }),
        )
        .route(
            "/documents/{id}",
            get(|Path(id): Path<String>| async move {
                if LEFT_OUT.contains(&id.as_str()) || READ.contains(&id.as_str()) {
                    Json(json!({ "data": document(&id) })).into_response()
                } else {
                    (
                        StatusCode::NOT_FOUND,
                        Json(json!({ "error": {
                                "code": "not_found", "message": "Registro não encontrado.",
                            } })),
                    )
                        .into_response()
                }
            }),
        )
        .fallback_service(fake_api(resource))
}

#[tokio::test]
async fn the_link_preview_does_not_find_a_payroll_document() {
    let assistant = super::attach::assistant_over(api("http://127.0.0.1/mcp".to_owned())).await;
    let links = json!([{ "target": "title", "id": PLAIN_TITLE }]);
    let unknown = super::attach::enrich(&assistant, UNKNOWN, links.clone()).await;
    for id in LEFT_OUT {
        let hidden = super::attach::enrich(&assistant, id, links.clone()).await;
        assert_eq!(hidden.blocked.as_ref().unwrap()["code"], "not_found");
        assert_eq!(hidden.blocked, unknown.blocked);
        assert_eq!(hidden.lines, unknown.lines);
    }
}

async fn read(server: &Server, token: &str, id: Option<&str>) -> (bool, String) {
    let arguments = id.map_or_else(
        || json!({ "operation_id": "finance_document_list" }),
        |id| json!({ "operation_id": "finance_document_get", "path": { "id": id } }),
    );
    server.call_as(token, "read", arguments).await
}

#[tokio::test]
async fn the_list_leaves_out_a_document_of_an_intercompany_payroll_title() {
    let server = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, text) = read(&server, token, None).await;
        assert!(!is_error, "{text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        let ids: Vec<&str> = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|document| document["id"].as_str())
            .collect();
        assert_eq!(ids, READ, "{token}: {text}");
        assert_eq!(body["meta"]["total"], 6, "{token}");
        for kept in [FILE_NAME, ORIGINAL_NAME, DESCRIPTION, ESTABLISHMENT] {
            assert!(!text.contains(kept), "{token}: {text}");
        }
        for id in LEFT_OUT {
            assert!(!text.contains(id), "{token}: {text}");
        }
    }
}

#[tokio::test]
async fn the_get_refuses_a_document_of_an_intercompany_payroll_title() {
    refused(BY_TITLE).await;
}

#[tokio::test]
async fn the_get_refuses_a_document_of_the_settlement_of_that_title() {
    refused(BY_SETTLEMENT).await;
}

#[tokio::test]
async fn the_get_refuses_a_document_also_linked_to_an_ordinary_title() {
    refused(BY_BOTH).await;
}

async fn refused(id: &str) {
    let server = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, text) = read(&server, token, Some(id)).await;
        for kept in [FILE_NAME, ORIGINAL_NAME, DESCRIPTION, ESTABLISHMENT] {
            assert!(!text.contains(kept), "{token}: {kept} in {text}");
        }
        assert_eq!((is_error, text.as_str()), (true, UNAVAILABLE), "{token}");
        let unknown = read(&server, token, Some(UNKNOWN)).await;
        assert_eq!((is_error, text), unknown, "{token}");
    }
}

#[tokio::test]
async fn a_document_linked_only_to_an_ordinary_title_is_read_whole() {
    let server = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, text) = read(&server, token, Some(PLAIN)).await;
        assert!(!is_error, "{text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(body["data"]["description"], "Energia", "{token}");
        assert_eq!(body["data"]["links"][0]["title_id"], PLAIN_TITLE, "{token}");
        let (_, text) = read(&server, token, None).await;
        assert!(text.contains(PLAIN), "{token}: {text}");
    }
}

#[tokio::test]
async fn a_notice_with_only_payroll_documents_reads_as_no_repetition() {
    let server = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, text) = read(&server, token, Some(PAIR)).await;
        assert!(!is_error, "{text}");
        let pair: Value = serde_json::from_str(&text).unwrap();
        let (_, text) = read(&server, token, Some(PLAIN)).await;
        let alone: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(pair["data"]["description"], "Energia", "{token}");
        assert_eq!(
            pair["data"]["warnings"], alone["data"]["warnings"],
            "{token}"
        );
        assert_eq!(pair["data"]["warnings"]["duplicates"], json!([]), "{token}");
    }
}

#[tokio::test]
async fn a_notice_keeps_its_ordinary_repetition() {
    let server = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, text) = read(&server, token, Some(TRIO)).await;
        assert!(!is_error, "{text}");
        let body: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            body["data"]["warnings"]["duplicates"],
            json!([ordinary_repetition()]),
            "{token}"
        );
    }
}

#[test]
fn a_title_s_documents_and_the_result_of_a_write_follow_the_same_rule() {
    let mut employees = Employees::default();
    employees.set_payroll(
        [PAYROLL_TITLE, PAYROLL_SETTLEMENT]
            .map(|id| Uuid::parse_str(id).unwrap())
            .into(),
        true,
        HashSet::new(),
    );
    let mut groups = json!({ "data": {
        "own": [document(BY_BOTH), document(TRIO)],
        "settlements": [{ "settlement_id": PLAIN_TITLE, "documents": [document(PAIR)] }],
    } });
    crate::privacy::apply("finance_title_documents", &mut groups, &employees).unwrap();
    let own = groups["data"]["own"].as_array().unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(
        own[0]["warnings"]["duplicates"],
        json!([ordinary_repetition()])
    );
    let paid = &groups["data"]["settlements"][0]["documents"][0];
    assert_eq!(paid["id"], PAIR);
    assert_eq!(paid["warnings"]["duplicates"], json!([]));

    let mut written = json!({ "data": document(PAIR) });
    crate::privacy::apply("", &mut written, &employees).unwrap();
    assert_eq!(written["data"]["warnings"]["duplicates"], json!([]));
    let mut written = json!({ "data": document(BY_BOTH) });
    assert_eq!(
        crate::privacy::apply("", &mut written, &employees),
        Err(UNAVAILABLE)
    );
}

#[test]
fn the_receipt_of_a_bill_is_read_unless_its_link_is_a_payroll_record() {
    let receipt = |link: &str| {
        let mut document = document(PLAIN);
        document["links"] = json!([]);
        document["card_bill_payments"] = json!([{
            "id": link, "card_bill_payment_id": PLAIN_TITLE, "reversed": false,
            "label": "Pagamento da fatura",
        }]);
        document
    };
    let mut employees = Employees::default();
    employees.set_payroll(
        HashSet::from([Uuid::parse_str(PAYROLL_SETTLEMENT).unwrap()]),
        true,
        HashSet::new(),
    );
    let get = |document: Value| {
        crate::privacy::apply(
            "finance_document_get",
            &mut json!({ "data": document }),
            &employees,
        )
    };
    assert_eq!(get(receipt(PLAIN_TITLE)), Ok(()));
    assert_eq!(get(receipt(PAYROLL_SETTLEMENT)), Err(UNAVAILABLE));
    let mut also_linked = receipt(PAYROLL_SETTLEMENT);
    also_linked["links"] = json!([link("title", PLAIN_TITLE, None)]);
    assert_eq!(get(also_linked), Err(UNAVAILABLE));
}

#[test]
fn a_document_is_left_out_unless_every_link_to_a_bills_payment_can_be_read() {
    let employees = Employees::default();
    let withheld = |links: Value, payments: Option<Value>| {
        let mut document = document(PLAIN);
        document["links"] = links;
        let fields = document.as_object_mut().unwrap();
        match payments {
            Some(payments) => fields.insert("card_bill_payments".to_owned(), payments),
            None => fields.remove("card_bill_payments"),
        };
        employees.withholds_document(&document)
    };
    let linked = || json!([link("title", PLAIN_TITLE, None)]);
    let payment = || json!({ "id": PLAIN_TITLE });

    assert!(!withheld(linked(), None));
    assert!(!withheld(linked(), Some(json!([]))));
    assert!(!withheld(linked(), Some(json!([payment()]))));
    assert!(!withheld(json!([]), Some(json!([payment()]))));

    assert!(withheld(json!([]), None));
    assert!(withheld(json!([]), Some(json!([]))));
    for unreadable in [
        Value::Null,
        json!("texto"),
        json!(1),
        json!({ "id": PLAIN_TITLE }),
        json!([payment(), { "label": "Pagamento da fatura" }]),
        json!([payment(), { "id": null }]),
        json!([payment(), { "id": 1 }]),
        json!([payment(), PLAIN_TITLE]),
        json!([payment(), null]),
    ] {
        assert!(withheld(linked(), Some(unreadable.clone())), "{unreadable}");
        assert!(
            withheld(json!([]), Some(unreadable.clone())),
            "{unreadable}"
        );
    }
}

#[test]
fn a_document_whose_links_cannot_be_read_is_left_out() {
    let employees = Employees::default();
    let mut without_a_title = link("title", PLAIN_TITLE, None);
    without_a_title["title_id"] = Value::Null;
    let mut broken = vec![
        document(PLAIN),
        document(PLAIN),
        document(PLAIN),
        document(PLAIN),
    ];
    broken[0].as_object_mut().unwrap().remove("links");
    broken[1]["links"] = Value::Null;
    broken[2]["links"] = json!([]);
    broken[3]["links"] = json!([link("title", PLAIN_TITLE, None), without_a_title]);
    for document in &broken {
        assert_eq!(
            crate::privacy::apply(
                "finance_document_get",
                &mut json!({ "data": document }),
                &employees
            ),
            Err(UNAVAILABLE)
        );
    }
    broken.push(document(PLAIN));
    let mut list = json!({ "data": broken });
    crate::privacy::apply("finance_document_list", &mut list, &employees).unwrap();
    assert_eq!(list, json!({ "data": [document(PLAIN)] }));
}
