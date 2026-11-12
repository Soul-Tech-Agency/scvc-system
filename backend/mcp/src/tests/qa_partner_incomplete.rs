//! QA [Backend] #79 B5: the assistant and a partner without CPF/CNPJ
//! (ADR 0026 B5, D3, D7; spec AC-24, AC-25), for the gaps of the slice tests.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, RawQuery};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{FULL, INCOMPLETE_PARTNER, WRITER, fake_api, server_with};

const NULL_PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a1";
const SALE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000a2";
const BOTH: &str = "Cadastro incompleto: faltam CPF/CNPJ e telefone.";
const NO_DOCUMENT: &str = "Cadastro incompleto: falta CPF/CNPJ.";
const NO_PHONE: &str = "Cadastro incompleto: falta telefone.";
const CARRIER_MESSAGE: &str =
    "Não é possível emitir NF-e: o transportador Transportes Rápido está sem CPF/CNPJ.";

async fn writer() -> super::Server {
    let ledger = Shared::default();
    server_with(move |resource| write_api(resource, ledger)).await
}

async fn call(server: &super::Server, token: &str, tool: &str, arguments: Value) -> (bool, Value) {
    let (is_error, text) = server.call_as(token, tool, arguments).await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn incomplete_lines(shown: &Value) -> Vec<String> {
    shown["items"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|item| item["lines"].as_array().cloned().unwrap_or_default())
        .filter_map(|line| line.as_str().map(str::to_owned))
        .filter(|line| line.contains("Cadastro incompleto"))
        .collect()
}

/// The generic `preview_write` of a register: only one field missing, both,
/// none; the line ends the item's own line.
#[tokio::test]
async fn generic_register_previews_name_exactly_what_will_be_missing() {
    let server = writer().await;
    let cases = [
        (
            json!({ "name": "Ana", "phone": "(14) 98888-7777", "person_kind": "individual", "types": ["producer"] }),
            vec![NO_DOCUMENT],
        ),
        (
            json!({ "name": "Ana", "document": "52998224725", "types": ["producer"] }),
            vec![NO_PHONE],
        ),
        (
            json!({ "name": "Ana", "document": "", "phone": "  ", "person_kind": "company", "types": ["producer"] }),
            vec![BOTH],
        ),
        (
            json!({ "name": "Ana", "document": "52998224725", "phone": "(14) 98888-7777", "types": ["producer"] }),
            vec![],
        ),
    ];
    for (body, expected) in cases {
        let (is_error, shown) = call(
            &server,
            FULL,
            "preview_write",
            json!({ "items": [{ "operation_id": "party_partner_register", "body": body }] }),
        )
        .await;

        assert!(!is_error, "{shown}");
        let lines = incomplete_lines(&shown);
        assert_eq!(lines.len(), expected.len(), "{body} {shown}");
        for (line, expected) in lines.iter().zip(expected) {
            assert!(line.ends_with(expected), "{line}");
        }
    }
}

/// Without a document and without `person_kind` the preview is not refused
/// (party refuses it on apply with 422 `person_kind`); it still tells the
/// partner is incomplete, so the member sees it before confirming.
#[tokio::test]
async fn a_register_without_document_and_kind_still_previews_and_tells_incomplete() {
    let server = writer().await;

    let (is_error, shown) = call(
        &server,
        FULL,
        "preview_write",
        json!({ "items": [{ "operation_id": "party_partner_register",
            "body": { "name": "Ana", "types": ["producer"] } }] }),
    )
    .await;

    assert!(!is_error, "{shown}");
    assert!(shown["apply"].is_object(), "{shown}");
    assert_eq!(incomplete_lines(&shown).len(), 1);
    assert!(incomplete_lines(&shown)[0].ends_with(BOTH));
}

/// The generic `preview_write` of an update starts from the record's
/// `missing_fields`: `phone: ""` adds the phone, `phone: null` keeps it,
/// `document: null` clears a complete partner's document.
#[tokio::test]
async fn generic_update_previews_follow_the_record_and_the_body() {
    let server = writer().await;
    let cases = [
        (INCOMPLETE_PARTNER, json!({ "phone": "" }), vec![BOTH]),
        (
            INCOMPLETE_PARTNER,
            json!({ "phone": null }),
            vec![NO_DOCUMENT],
        ),
        (INCOMPLETE_PARTNER, json!({ "phones": [] }), vec![BOTH]),
        (
            "0190a8a8-7b1c-7c3e-8f00-000000000009",
            json!({ "document": null }),
            vec![NO_DOCUMENT],
        ),
        (
            "0190a8a8-7b1c-7c3e-8f00-000000000009",
            json!({ "name": "Outro" }),
            vec![],
        ),
    ];
    for (id, body, expected) in cases {
        let (is_error, shown) = call(
            &server,
            FULL,
            "preview_write",
            json!({ "items": [{ "operation_id": "party_partner_update",
                "path_params": { "id": id }, "body": body }] }),
        )
        .await;

        assert!(!is_error, "{shown}");
        let lines = incomplete_lines(&shown);
        assert_eq!(lines.len(), expected.len(), "{id} {body} {shown}");
        for (line, expected) in lines.iter().zip(expected) {
            assert!(line.ends_with(expected), "{line}");
        }
    }
}

/// The slice-2 `party_preview_partners` update path: filling the document of
/// an incomplete partner leaves no line; clearing its phone names both.
#[tokio::test]
async fn slice_two_update_previews_follow_the_record_and_the_body() {
    let server = writer().await;
    let cases = [
        (json!({ "document": "52998224725" }), vec![]),
        (json!({ "phone": "" }), vec![BOTH]),
        (json!({ "name": "Sem CPF Ltda" }), vec![NO_DOCUMENT]),
    ];
    for (body, expected) in cases {
        let (is_error, shown) = call(
            &server,
            WRITER,
            "party_preview_partners",
            json!({ "items": [{ "action": "update", "id": INCOMPLETE_PARTNER, "body": body }] }),
        )
        .await;

        assert!(!is_error, "{shown}");
        let lines = incomplete_lines(&shown);
        assert_eq!(lines, expected, "{body} {shown}");
    }
}

/// The slice-2 register previews: only one missing.
#[tokio::test]
async fn slice_two_register_previews_name_only_what_is_missing() {
    let server = writer().await;
    for (body, expected) in [
        (
            json!({ "name": "Ana", "phone": "(14) 98888-7777", "person_kind": "individual", "types": ["producer"] }),
            vec![NO_DOCUMENT],
        ),
        (
            json!({ "name": "Ana", "document": "52998224725", "types": ["producer"] }),
            vec![NO_PHONE],
        ),
    ] {
        let (is_error, shown) = call(
            &server,
            WRITER,
            "party_preview_partners",
            json!({ "items": [{ "action": "create", "body": body }] }),
        )
        .await;

        assert!(!is_error, "{shown}");
        assert_eq!(incomplete_lines(&shown), expected, "{body} {shown}");
    }
}

type Queries = Arc<Mutex<Vec<Option<String>>>>;

/// A fake API whose partner list and get answer a partner without document;
/// every other route falls back to the shared fake.
async fn reader(queries: Queries) -> super::Server {
    server_with(move |resource| {
        Router::new()
            .route(
                "/partners",
                get(move |RawQuery(query): RawQuery| {
                    queries.lock().unwrap().push(query);
                    async {
                        Json(json!({ "data": [
                            { "id": NULL_PARTNER, "name": "Sem CPF", "document": null,
                              "person_kind": "individual", "phone": null, "types": ["producer"],
                              "incomplete": true, "missing_fields": ["document", "phone"] },
                        ], "meta": { "page": 1, "per_page": 20, "total": 1 } }))
                    }
                }),
            )
            .route(
                "/partners/{id}",
                get(|Path(id): Path<String>| async move {
                    Json(json!({ "data": {
                        "id": id, "name": "Sem CPF", "document": null, "person_kind": "company",
                        "phone": "+5514988887777",
                        "phones": [{ "phone": "+5514988887777", "label": "Escritório", "is_main": true }],
                        "types": ["producer"], "incomplete": true, "missing_fields": ["document"],
                    } }))
                }),
            )
            .fallback_service(fake_api(resource))
    })
    .await
}

/// AC-25: list and get with a null document answer the flags; the list
/// forwards `incomplete` and still drops document and phone.
#[tokio::test]
async fn read_tools_answer_a_partner_without_document_with_its_flags() {
    let queries = Queries::default();
    let server = reader(queries.clone()).await;

    let (is_error, text) = server
        .call(
            "read",
            json!({ "operation_id": "party_partner_list", "query": { "incomplete": true } }),
        )
        .await;
    assert!(!is_error, "{text}");
    let list: Value = serde_json::from_str(&text).unwrap();
    let item = &list["data"][0];
    assert_eq!(item["incomplete"], true, "{list}");
    assert_eq!(item["missing_fields"], json!(["document", "phone"]));
    assert_eq!(item["person_kind"], "individual");
    assert!(
        item.get("document").is_none() && item.get("phone").is_none(),
        "{list}"
    );
    assert!(
        queries
            .lock()
            .unwrap()
            .iter()
            .flatten()
            .any(|query| query.contains("incomplete=true")),
        "{:?}",
        queries.lock().unwrap()
    );

    let (is_error, text) = server
        .call(
            "read",
            json!({ "operation_id": "party_partner_get", "path": { "id": NULL_PARTNER } }),
        )
        .await;
    assert!(!is_error, "{text}");
    let one: Value = serde_json::from_str(&text).unwrap();
    assert!(one["data"]["document"].is_null(), "{one}");
    assert_eq!(one["data"]["missing_fields"], json!(["document"]));
    assert_eq!(one["data"]["person_kind"], "company");
    assert!(!text.contains("Escritório"), "{text}");
}

/// AC-25 "the right role": the NF-e issue preview refused with
/// `carrier_incomplete` shows the API's message naming the carrier and the
/// carrier hint, never the customer's.
#[tokio::test]
async fn the_issue_preview_refused_for_the_carrier_names_the_carrier() {
    let ledger = Shared::default();
    let server = server_with(move |resource| {
        write_api(resource, ledger).route(
            "/invoices/issue/preview",
            post(|| async {
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({ "error": { "code": "carrier_incomplete", "message": CARRIER_MESSAGE } })),
                )
                    .into_response()
            }),
        )
    })
    .await;

    let (is_error, answer) = call(
        &server,
        FULL,
        "preview_write",
        json!({ "items": [{ "operation_id": "fiscal_invoice_issue",
            "body": { "sale_id": SALE } }] }),
    )
    .await;

    assert!(!is_error, "{answer}");
    assert_eq!(answer["apply"], Value::Null);
    let item = &answer["items"][0];
    assert_eq!(item["ready"], false);
    assert_eq!(item["check"]["code"], "carrier_incomplete");
    assert_eq!(item["check"]["message"], CARRIER_MESSAGE);
    let hint = item["check"]["hint"].as_str().unwrap();
    assert!(
        hint.contains("transportador") && !hint.contains("cliente"),
        "{hint}"
    );
    let text = answer.to_string();
    assert!(text.contains(&format!(
        "A nota não pode ser emitida agora: {CARRIER_MESSAGE}"
    )));
}

/// Commit 96caaf71: the `preview_write` description, which full connections
/// read instead of `PARTNERS`, says the document and phone may be blank and
/// asks only for the person kind.
#[tokio::test]
async fn the_preview_write_description_lets_a_partner_be_incomplete() {
    let server = writer().await;
    let body: Value = server
        .rpc(Some(FULL), "tools/list", json!({}))
        .await
        .json()
        .await
        .unwrap();
    let description = body["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "preview_write")
        .unwrap()["description"]
        .as_str()
        .unwrap()
        .to_owned();
    for needed in [
        "CPF/CNPJ e telefone podem ficar em branco",
        "cadastro incompleto",
        "pessoa física ou jurídica",
        "person_kind",
    ] {
        assert!(description.contains(needed), "{needed}: {description}");
    }
}

/// The whole embedded catalog after the #79 contract fix: the person-kind
/// enums never cross. individual|company only on partner operations;
/// member|employee only off them; and every tasks operation that names a
/// person kind says member|employee.
#[test]
fn no_tool_mixes_the_partner_and_the_tasks_person_kinds() {
    fn enums(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(fields) => {
                if let Some(values) = fields.get("enum") {
                    found.push(values.clone());
                }
                fields.values().for_each(|child| enums(child, found));
            }
            Value::Array(items) => items.iter().for_each(|item| enums(item, found)),
            _ => {}
        }
    }
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    let partner_kinds = json!(["individual", "company"]);
    let people = json!(["member", "employee"]);
    let (mut with_partner_kinds, mut with_people) = (Vec::new(), Vec::new());
    for operation in catalog.operations() {
        let described = operation.describe_full();
        let id = operation.id.clone();
        let mut found = Vec::new();
        enums(&described, &mut found);
        if let Some(body) = operation.body.as_ref() {
            enums(body, &mut found);
        }
        if found.contains(&partner_kinds) {
            with_partner_kinds.push(id.clone());
        }
        if found.contains(&people) {
            with_people.push(id);
        }
    }
    assert!(
        with_partner_kinds
            .iter()
            .all(|id| id.starts_with("party_partner_")),
        "{with_partner_kinds:?}"
    );
    for id in ["party_partner_register", "party_partner_update"] {
        assert!(
            with_partner_kinds.contains(&id.to_owned()),
            "{with_partner_kinds:?}"
        );
    }
    assert!(
        with_people.iter().all(|id| !id.starts_with("party_")),
        "{with_people:?}"
    );
    assert!(
        with_people.contains(&"tasks_task_list".to_owned()),
        "{with_people:?}"
    );
}
