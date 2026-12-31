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

// QA merge #79 B5 + MCP fixes (c3576f65): B5's incomplete-partner previews under
// the strict preview (unknown fields refused, nested schemas inlined).

/// Generic register and update previews of an incomplete partner (both
/// missing, only the document, only the phone) are accepted with B5's line and
/// an `apply`; each one is registered once.
#[tokio::test]
async fn merge_incomplete_partner_previews_are_accepted_by_the_strict_preview() {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| write_api(resource, shared)).await;
    let cases = [
        (
            "party_partner_register",
            None,
            json!({ "name": "Ana", "types": ["producer"], "person_kind": "individual",
                "document": null, "phone": null, "phones": [] }),
            BOTH,
        ),
        (
            "party_partner_register",
            None,
            json!({ "name": "Ana", "types": ["producer"], "person_kind": "individual",
                "phones": [{ "phone": "(14) 98888-7777", "is_main": true }] }),
            NO_DOCUMENT,
        ),
        (
            "party_partner_register",
            None,
            json!({ "name": "Ana", "types": ["producer"], "document": "52998224725" }),
            NO_PHONE,
        ),
        (
            "party_partner_update",
            Some(INCOMPLETE_PARTNER),
            json!({ "phones": [] }),
            BOTH,
        ),
        (
            "party_partner_update",
            Some(INCOMPLETE_PARTNER),
            json!({ "name": "Sem CPF Ltda", "phone": null }),
            NO_DOCUMENT,
        ),
        (
            "party_partner_update",
            Some(INCOMPLETE_PARTNER),
            json!({ "document": "52998224725", "phone": "" }),
            NO_PHONE,
        ),
    ];
    for (registered, (operation, id, body, expected)) in cases.into_iter().enumerate() {
        let mut item = json!({ "operation_id": operation, "body": body });
        if let Some(id) = id {
            item["path_params"] = json!({ "id": id });
        }
        let (is_error, shown) =
            call(&server, FULL, "preview_write", json!({ "items": [item] })).await;

        assert!(!is_error, "{item} {shown}");
        assert!(shown["apply"].is_object(), "{item} {shown}");
        let lines = incomplete_lines(&shown);
        assert_eq!(lines.len(), 1, "{item} {shown}");
        assert!(lines[0].ends_with(expected), "{item} {}", lines[0]);
        assert_eq!(ledger.lock().unwrap().previews.len(), registered + 1);
    }
    assert_eq!(ledger.lock().unwrap().runs, 0);
}

/// The same incomplete-partner bodies with one unknown field (top level, a
/// response-only field echoed back, or nested in a phone) are refused naming
/// the field, with no B5 line and nothing registered.
#[tokio::test]
async fn merge_an_unknown_field_in_an_incomplete_partner_body_is_refused_by_name() {
    let ledger = Shared::default();
    let shared = Arc::clone(&ledger);
    let server = server_with(move |resource| write_api(resource, shared)).await;
    let register = |extra: (&str, Value)| {
        let mut body = json!({ "name": "Ana", "types": ["producer"], "person_kind": "individual" });
        body[extra.0] = extra.1;
        json!({ "operation_id": "party_partner_register", "body": body })
    };
    let update = |body: Value| {
        json!({ "operation_id": "party_partner_update",
            "path_params": { "id": INCOMPLETE_PARTNER }, "body": body })
    };
    let cases = [
        (
            register(("cpf", json!("52998224725"))),
            "body: campo desconhecido cpf.",
        ),
        (
            register(("missing_fields", json!(["document", "phone"]))),
            "body: campo desconhecido missing_fields.",
        ),
        (
            register((
                "phones",
                json!([{ "phone": "(14) 98888-7777", "is_main": true, "whatsapp": true }]),
            )),
            "body.phones[0]: campo desconhecido whatsapp.",
        ),
        (
            update(json!({ "phones": [], "incomplete": false })),
            "body: campo desconhecido incomplete.",
        ),
        (
            update(json!({ "document": null, "telefone": "" })),
            "body: campo desconhecido telefone.",
        ),
    ];
    for (item, refusal) in cases {
        let (is_error, shown) =
            call(&server, FULL, "preview_write", json!({ "items": [item] })).await;

        let text = shown.to_string();
        assert!(is_error, "{item} {text}");
        assert!(text.contains(refusal), "{refusal}: {text}");
        assert!(!text.contains("Cadastro incompleto"), "{text}");
    }
    let ledger = ledger.lock().unwrap();
    assert_eq!(ledger.previews.len(), 0);
    assert_eq!(ledger.runs, 0);
}

/// The carrier hint names no field: the message above it says what is missing.
#[test]
fn the_carrier_incomplete_hint_points_to_the_message_above() {
    assert_eq!(
        crate::enrichers::hint("carrier_incomplete"),
        Some(
            "Acerte o transportador do frete da venda (a mensagem acima diz o que falta) e peça a prévia de novo. O assistente pode ajudar a alterar o cadastro, com prévia."
        )
    );
}

/// With inline depth the partner and tasks bodies are complete (no `$ref`
/// left, the phone items and the responsibles keep their properties) and the
/// person kinds stay apart: partner individual|company, tasks member|employee.
#[test]
fn merge_the_catalog_keeps_the_person_kinds_apart_with_complete_nested_schemas() {
    fn has_ref(value: &Value) -> bool {
        match value {
            Value::Object(fields) => fields.contains_key("$ref") || fields.values().any(has_ref),
            Value::Array(items) => items.iter().any(has_ref),
            _ => false,
        }
    }
    fn enums(value: &Value) -> Vec<Value> {
        let mut found = Vec::new();
        fn walk(value: &Value, found: &mut Vec<Value>) {
            match value {
                Value::Object(fields) => {
                    if let Some(values) = fields.get("enum") {
                        found.push(values.clone());
                    }
                    fields.values().for_each(|child| walk(child, found));
                }
                Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
                _ => {}
            }
        }
        walk(value, &mut found);
        found
    }
    fn properties_of_items(schema: &Value) -> Value {
        let items = &schema["items"];
        let object = items["properties"].clone();
        if object.is_object() {
            return object;
        }
        ["anyOf", "oneOf", "allOf"]
            .iter()
            .filter_map(|key| items[*key].as_array())
            .flatten()
            .find(|option| option["properties"].is_object())
            .map_or(Value::Null, |found| found["properties"].clone())
    }
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    let operation = |id: &str| {
        catalog
            .operations()
            .find(|operation| operation.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let partner_kinds = json!(["individual", "company"]);
    let people = json!(["member", "employee"]);

    for id in ["party_partner_register", "party_partner_update"] {
        let body = operation(id).body.clone().unwrap();
        assert!(!has_ref(&body), "{id}: {body}");
        let kind = &body["properties"]["person_kind"];
        assert!(enums(kind).contains(&partner_kinds), "{id}: {kind}");
        assert!(!enums(&body).contains(&people), "{id}: {body}");
        let phone = properties_of_items(&body["properties"]["phones"]);
        assert!(
            phone["phone"].is_object() && phone["is_main"].is_object(),
            "{id}: {body}"
        );
    }

    let body = operation("tasks_task_register").body.clone().unwrap();
    assert!(!has_ref(&body), "{body}");
    let responsible = properties_of_items(&body["properties"]["responsibles"]);
    assert!(responsible["id"].is_object(), "{body}");
    assert_eq!(enums(&responsible["kind"]), vec![people.clone()], "{body}");
    assert!(!enums(&body).contains(&partner_kinds), "{body}");

    let list = operation("tasks_task_list").describe_full();
    assert!(enums(&list).contains(&people), "{list}");
    assert!(!enums(&list).contains(&partner_kinds), "{list}");
}
