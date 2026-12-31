//! AC-8c: an employee's full name or document inside a text is read as "[funcionário]", what the
//! assistant typed is shown and saved as typed, and a write over the mark is refused. The API is
//! faked.

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::writes::{Shared, write_api};
use super::{COMPANY, EMPLOYEE, FULL, TOKEN, WRITER, server_with};
use crate::privacy::MARKED;

const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000270";
const PLAIN_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000271";
const REFUSED_TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000273";
const PRODUCER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000272";
const NAME: &str = "José da Silva";
const LONGER: &str = "José da Silva Filho";
const HIDDEN_REFUSAL: &str = "Esta conta está marcada para reembolso a [funcionário].";

async fn employees() -> Json<Value> {
    Json(json!({
        "data": [{ "id": EMPLOYEE, "name": NAME, "document": "11144477735" }],
        "namesakes": [LONGER],
        "payroll_record_ids": [],
        "payroll_category_ids": [],
    }))
}

async fn title(Path(id): Path<String>) -> (StatusCode, Json<Value>) {
    if id == REFUSED_TITLE {
        return refused().await;
    }
    let description = if id == TITLE {
        format!("Vale de {NAME}, CPF 111.444.777-35")
    } else {
        "Energia".to_owned()
    };
    let title = json!({ "data": {
        "id": id, "origin": "manual", "version": 3, "description": description,
        "partner_id": PRODUCER, "partner_name": LONGER,
        "installments": [{ "number": 1, "due_on": "2026-11-10", "amount": 1000, "open": 1000 }],
    } });
    (StatusCode::OK, Json(title))
}

async fn refused() -> (StatusCode, Json<Value>) {
    (
        StatusCode::CONFLICT,
        Json(json!({ "error": {
            "code": "title_marked_for_reimbursement",
            "message": format!("Esta conta está marcada para reembolso a {NAME}."),
        } })),
    )
}

async fn server() -> (super::Server, Shared) {
    let ledger = Shared::default();
    let shared = ledger.clone();
    let server = server_with(move |resource| {
        Router::new()
            .route("/assistant/employees", get(employees))
            .route("/titles/{id}", get(title).patch(refused))
            .route("/titles/{id}/not-charged/preview", post(refused))
            .fallback_service(write_api(resource, shared))
    })
    .await;
    (server, ledger)
}

async fn call(server: &super::Server, token: &str, tool: &str, arguments: Value) -> (bool, Value) {
    let (is_error, text) = server.call_as(token, tool, arguments).await;
    (
        is_error,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn edits(id: &str, body: Value) -> [(&'static str, &'static str, Value); 2] {
    [
        (
            FULL,
            "preview_write",
            json!({ "items": [{
                "operation_id": "finance_title_update", "path_params": { "id": id }, "body": body,
            }] }),
        ),
        (
            WRITER,
            "finance_preview_titles",
            json!({ "items": [{ "action": "update", "id": id, "body": body }] }),
        ),
    ]
}

fn new_partner(name: &str) -> Value {
    json!({ "items": [{ "action": "create", "body": {
        "name": name, "document": "52998224725", "phone": "(14) 98888-7777", "types": ["producer"],
    } }] })
}

#[tokio::test]
async fn a_read_hides_the_employee_in_a_text_and_keeps_the_producer_in_every_scope() {
    let (server, _) = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, body) = call(
            &server,
            token,
            "read",
            json!({
                "company_id": COMPANY, "operation_id": "finance_title_get", "path": { "id": TITLE },
            }),
        )
        .await;
        assert!(!is_error, "{body}");
        assert_eq!(
            body["data"]["description"],
            "Vale de [funcionário], CPF [funcionário]"
        );
        assert_eq!(body["data"]["partner_name"], LONGER);
    }
}

#[tokio::test]
async fn a_typed_name_is_saved_as_typed_and_the_answer_hides_it() {
    let (server, ledger) = server().await;
    let name = format!("Cerealista {NAME}");
    let (is_error, shown) = call(
        &server,
        WRITER,
        "party_preview_partners",
        new_partner(&name),
    )
    .await;
    assert!(!is_error, "{shown}");
    assert_eq!(shown["items"][0]["after"]["name"], name);
    assert_eq!(ledger.lock().unwrap().previews[0][0]["body"]["name"], name);

    let (is_error, done) = call(&server, WRITER, "apply_confirmed", shown["apply"].clone()).await;
    assert!(!is_error, "{done}");
    assert_eq!(done["items"][0]["status"], "done");
    assert_eq!(done["items"][0]["data"]["name"], "Cerealista [funcionário]");
}

#[tokio::test]
async fn a_refusal_of_the_api_hides_the_name_it_carries() {
    let (server, _) = server().await;
    let typed = format!("Vale de {NAME}");
    for (token, tool, arguments) in edits(PLAIN_TITLE, json!({ "description": typed })) {
        let (is_error, shown) = call(&server, token, tool, arguments).await;
        assert!(!is_error, "{shown}");
        assert_eq!(shown["items"][0]["before"]["description"], "Energia");
        assert_eq!(shown["items"][0]["after"]["description"], typed);
        let (_, done) = call(&server, token, "apply_confirmed", shown["apply"].clone()).await;
        assert_eq!(done["items"][0]["message"], HIDDEN_REFUSAL, "{done}");
    }

    let (is_error, refusal) = call(
        &server,
        FULL,
        "read",
        json!({
            "company_id": COMPANY, "operation_id": "finance_title_not_charged_preview",
            "path": { "id": PLAIN_TITLE },
            "body": { "amount": 1000, "settled_on": "2026-12-14", "reason": "Acordo", "version": 3 },
        }),
    )
    .await;
    assert!(is_error);
    assert_eq!(refusal, HIDDEN_REFUSAL);
}

#[tokio::test]
async fn a_refused_read_hides_the_name_it_carries_in_every_scope() {
    let (server, _) = server().await;
    for token in [TOKEN, WRITER, FULL] {
        let (is_error, refusal) = call(
            &server,
            token,
            "read",
            json!({
                "company_id": COMPANY, "operation_id": "finance_title_get",
                "path": { "id": REFUSED_TITLE },
            }),
        )
        .await;
        assert!(is_error);
        assert_eq!(refusal, HIDDEN_REFUSAL);
    }

    for (token, tool, arguments) in edits(REFUSED_TITLE, json!({ "description": "Luz" })) {
        let (is_error, refusal) = call(&server, token, tool, arguments).await;
        assert!(is_error);
        assert_eq!(refusal, format!("Item 0: {HIDDEN_REFUSAL}"), "{tool}");
    }
}

#[tokio::test]
async fn a_write_that_sends_the_mark_or_replaces_a_text_that_has_it_is_refused() {
    let (server, ledger) = server().await;
    let with_the_mark = edits(
        PLAIN_TITLE,
        json!({ "description": "Vale de [funcionário], corrigido" }),
    );
    let over_the_mark = edits(TITLE, json!({ "description": "Luz" }));
    let created = (
        WRITER,
        "party_preview_partners",
        new_partner("[Funcionario]"),
    );
    for (token, tool, arguments) in with_the_mark
        .into_iter()
        .chain(over_the_mark)
        .chain([created])
    {
        let (is_error, refusal) = call(&server, token, tool, arguments).await;
        assert!(is_error, "{refusal}");
        assert_eq!(refusal, format!("Item 0: {MARKED}"), "{tool}");
    }
    assert!(ledger.lock().unwrap().previews.is_empty());
}
