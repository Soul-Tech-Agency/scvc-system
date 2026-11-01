use std::sync::{Arc, Mutex};

use axum::extract::RawQuery;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Value, json};

use super::{
    ABSENT, BOTH, BROKEN, COMPANY, COMPANY_B, CROWD, DOWN, FLAKY, ME_404, MULTI, NO_COMPANIES,
    WRITER, fake_api, server_with,
};

type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

fn company_of(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-company-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

async fn multi() -> (super::Server, Seen) {
    let seen = Seen::default();
    let recorder = Arc::clone(&seen);
    let registered: Arc<Mutex<Option<String>>> = Arc::default();
    let server = server_with(move |resource| {
        let tape = Arc::clone(&recorder);
        let registering = Arc::clone(&registered);
        let claiming = Arc::clone(&registered);
        fake_api(resource)
            .route(
                "/accounts",
                get(|headers: HeaderMap, RawQuery(query): RawQuery| async move {
                    if company_of(&headers).as_deref() == Some(COMPANY_B)
                        && query.is_some_and(|query| query.contains("per_page=77"))
                    {
                        return StatusCode::TOO_MANY_REQUESTS.into_response();
                    }
                    Json(json!({ "data": [], "meta": { "page": 1, "per_page": 20, "total": 0 } }))
                        .into_response()
                }),
            )
            .route(
                "/partners",
                post(move |headers: HeaderMap| {
                    let claiming = Arc::clone(&claiming);
                    async move {
                        let registered = claiming.lock().unwrap().clone();
                        if registered.is_some() && registered != company_of(&headers) {
                            return (
                                StatusCode::NOT_FOUND,
                                Json(json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } })),
                            )
                                .into_response();
                        }
                        (
                            StatusCode::CREATED,
                            Json(json!({ "data": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000bb", "name": "Ana" } })),
                        )
                            .into_response()
                    }
                }),
            )
            .route(
                "/assistant/confirmations",
                post(move |headers: HeaderMap| {
                    let registering = Arc::clone(&registering);
                    async move {
                        *registering.lock().unwrap() = company_of(&headers);
                        (
                            StatusCode::CREATED,
                            Json(json!({ "data": { "confirmation": "scc_test", "expires_at": "2026-10-27T12:10:00Z" } })),
                        )
                    }
                }),
            )
            .route(
                "/titles/{id}",
                get(|| async {
                    (
                        StatusCode::NOT_FOUND,
                        Json(json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } })),
                    )
                }),
            )
            .layer(axum::middleware::from_fn(
                move |request: axum::extract::Request, next: axum::middleware::Next| {
                    let tape = Arc::clone(&tape);
                    async move {
                        if request.uri().path() != "/oauth/introspect" {
                            tape.lock().unwrap().push((
                                request.uri().path().to_owned(),
                                company_of(request.headers()),
                            ));
                        }
                        next.run(request).await
                    }
                },
            ))
    })
    .await;
    (server, seen)
}

fn headers_of(seen: &Seen, path: &str) -> Vec<Option<String>> {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|(seen, _)| seen == path)
        .map(|(_, company)| company.clone())
        .collect()
}

#[tokio::test]
async fn list_companies_names_each_company_with_its_scope_and_owner_flag() {
    let (server, _) = multi().await;
    let (error, text) = server.call_as(MULTI, "list_companies", json!({})).await;
    assert!(!error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        body["companies"],
        json!([
            { "id": COMPANY, "name": "Fazenda Boa", "kind": "farm", "scope": "Acesso completo", "owner": true },
            { "id": COMPANY_B, "name": "Armazém Norte", "kind": "grain_merchant", "scope": "Somente consultar", "owner": false },
        ])
    );
}

#[tokio::test]
async fn a_read_with_several_companies_asks_which_one_and_calls_nothing() {
    let (server, seen) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "read",
            json!({ "operation_id": "finance_account_list" }),
        )
        .await;
    assert!(error);
    assert_eq!(
        text,
        "Pergunte ao membro em qual empresa. Use list_companies para ver as empresas desta conexão."
    );
    assert!(headers_of(&seen, "/accounts").is_empty());
}

#[tokio::test]
async fn a_read_sends_the_header_of_its_company_and_answers_with_the_company() {
    let (server, seen) = multi().await;
    let response = server
        .rpc(
            Some(MULTI),
            "tools/call",
            json!({ "name": "read", "arguments": {
                "operation_id": "finance_account_list", "company_id": COMPANY_B,
            } }),
        )
        .await;
    let body: Value = response.json().await.unwrap();
    let blocks = body["result"]["content"].as_array().unwrap();
    assert_eq!(blocks[0]["text"], "Empresa: Armazém Norte");
    let answer: Value = serde_json::from_str(blocks[1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        answer["company"],
        json!({ "id": COMPANY_B, "name": "Armazém Norte" })
    );
    assert_eq!(headers_of(&seen, "/accounts"), [Some(COMPANY_B.to_owned())]);
    assert_eq!(
        headers_of(&seen, "/assistant/companies"),
        [None],
        "the list is asked without a company"
    );
}

#[tokio::test]
async fn a_company_outside_the_connection_is_refused_without_calling_the_api() {
    let (server, seen) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "read",
            json!({ "operation_id": "finance_account_list",
                    "company_id": "0190a8a8-7b1c-7c3e-8f00-0000000000ff" }),
        )
        .await;
    assert!(error);
    assert_eq!(
        text,
        "Esta empresa não está nesta conexão. Use list_companies."
    );
    assert!(headers_of(&seen, "/accounts").is_empty());
}

#[tokio::test]
async fn a_company_consented_read_only_is_never_written_while_another_is_full() {
    let (server, _) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "preview_write",
            json!({ "company_id": COMPANY_B, "items": [
                { "operation_id": "finance_settlement_register", "body": {} },
            ] }),
        )
        .await;
    assert!(error);
    assert_eq!(
        text,
        "Esta empresa está conectada só para consulta. O assistente não grava nela."
    );
}

#[tokio::test]
async fn an_active_introspection_without_companies_is_a_401() {
    let (server, _) = multi().await;
    let response = server
        .rpc(Some(NO_COMPANIES), "tools/list", json!({}))
        .await;
    assert_eq!(response.status(), axum::http::StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_404_while_the_company_is_still_listed_is_not_blamed_on_the_connection() {
    let (server, _) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "read",
            json!({ "operation_id": "finance_title_get", "company_id": COMPANY,
                    "path": { "id": "0190a8a8-7b1c-7c3e-8f00-0000000000aa" } }),
        )
        .await;
    assert!(error);
    assert_ne!(
        text,
        "Esta empresa não está nesta conexão. Use list_companies."
    );
}

const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000cc";
const TITLE: &str = "0190a8a8-7b1c-7c3e-8f00-0000000000aa";
const READ_ONLY: &str =
    "Esta empresa está conectada só para consulta. O assistente não grava nela.";
const NOT_IN: &str = "Esta empresa não está nesta conexão. Use list_companies.";
const TOO_MANY: &str = "Muitas solicitações do assistente. Tente novamente em instantes.";

fn read_accounts(company: &str) -> Value {
    json!({ "operation_id": "finance_account_list", "company_id": company })
}

#[tokio::test]
async fn the_employees_filter_asks_for_the_picked_company_of_a_read_row_and_of_a_partners_titles_row()
 {
    let (server, seen) = multi().await;
    let (error, text) = server
        .call_as(MULTI, "read", read_accounts(COMPANY_B))
        .await;
    assert!(!error, "{text}");
    let (error, text) = server
        .call_as(
            WRITER,
            "read",
            json!({ "operation_id": "finance_account_list" }),
        )
        .await;
    assert!(!error, "{text}");
    assert_eq!(
        headers_of(&seen, "/assistant/employees"),
        [Some(COMPANY_B.to_owned()), Some(COMPANY.to_owned())]
    );
}

#[tokio::test]
async fn a_write_flow_sends_the_header_of_its_company_on_every_call() {
    let (server, seen) = multi().await;
    let (error, text) = server
        .call_as(
            BOTH,
            "party_preview_partners",
            json!({ "company_id": COMPANY_B, "items": [
                { "action": "create", "body": { "name": "Ana", "types": ["producer"] } },
                { "action": "update", "id": PARTNER, "body": { "name": "Ana" } },
            ] }),
        )
        .await;
    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer["summary"][0], "Empresa: Armazém Norte");
    assert_eq!(answer["apply"]["company_id"], COMPANY_B);
    let (error, text) = server
        .call_as(
            BOTH,
            "apply_confirmed",
            json!({
                "company_id": COMPANY_B,
                "confirmation": "scc_test",
                "items": [answer["apply"]["items"][0].clone()],
            }),
        )
        .await;
    assert!(!error, "{text}");
    let b = || vec![Some(COMPANY_B.to_owned())];
    assert_eq!(
        headers_of(&seen, "/assistant/employees"),
        [b(), b()].concat()
    );
    assert_eq!(headers_of(&seen, &format!("/partners/{PARTNER}")), b());
    assert_eq!(headers_of(&seen, "/assistant/confirmations"), b());
    assert_eq!(headers_of(&seen, "/partners"), b());
}

#[tokio::test]
async fn a_confirmation_of_one_company_applied_in_another_surfaces_the_api_404_message() {
    let (server, seen) = multi().await;
    let (_, text) = server
        .call_as(
            BOTH,
            "party_preview_partners",
            json!({ "company_id": COMPANY, "items": [
                { "action": "create", "body": { "name": "Ana", "types": ["producer"] } },
            ] }),
        )
        .await;
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer["apply"]["company_id"], COMPANY);
    let (_, text) = server
        .call_as(
            BOTH,
            "apply_confirmed",
            json!({
                "company_id": COMPANY_B,
                "confirmation": answer["apply"]["confirmation"],
                "items": answer["apply"]["items"],
            }),
        )
        .await;
    let applied: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(applied["company"]["id"], COMPANY_B);
    assert_eq!(applied["items"][0]["status"], "failed");
    assert_eq!(applied["items"][0]["code"], "not_found");
    assert_eq!(applied["items"][0]["message"], "Registro não encontrado.");
    assert_eq!(
        headers_of(&seen, "/partners"),
        [Some(COMPANY_B.to_owned())],
        "sent with the company of the call, so the API decides"
    );
}

#[tokio::test]
async fn a_404_after_the_company_left_the_connection_says_so() {
    let (server, seen) = multi().await;
    let (error, _) = server.call_as(FLAKY, "list_companies", json!({})).await;
    assert!(!error);
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    let (error, text) = server
        .call_as(
            FLAKY,
            "read",
            json!({ "operation_id": "finance_title_get", "company_id": COMPANY,
                    "path": { "id": TITLE } }),
        )
        .await;
    assert!(error);
    assert_eq!(text, NOT_IN);
    let (_, text) = server.call_as(FLAKY, "list_companies", json!({})).await;
    let body: Value = serde_json::from_str(&text).unwrap();
    let ids: Vec<&str> = body["companies"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["id"].as_str())
        .collect();
    assert_eq!(ids, [COMPANY_B]);
    assert_eq!(headers_of(&seen, "/assistant/companies").len(), 2);
}

#[tokio::test]
async fn a_company_missing_from_the_list_or_a_list_that_fails_is_never_used() {
    let (server, seen) = multi().await;
    let (error, text) = server
        .call_as(ABSENT, "read", read_accounts(COMPANY_B))
        .await;
    assert!(error);
    assert_eq!(text, NOT_IN);
    let (_, text) = server.call_as(ABSENT, "list_companies", json!({})).await;
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["companies"].as_array().unwrap().len(), 1);
    let (error, text) = server.call_as(DOWN, "read", read_accounts(COMPANY)).await;
    assert!(error);
    assert_ne!(text, NOT_IN);
    let (error, _) = server.call_as(DOWN, "list_companies", json!({})).await;
    assert!(error);
    assert!(headers_of(&seen, "/accounts").is_empty());
}

#[tokio::test]
async fn whoami_lists_the_companies_and_with_company_id_shows_the_scope_there() {
    let (server, _) = multi().await;
    let (error, text) = server.call_as(MULTI, "whoami", json!({})).await;
    assert!(!error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["member"]["name"], "Ana");
    assert_eq!(body["companies"].as_array().unwrap().len(), 2);
    assert!(body.get("company").is_none());
    let (error, text) = server
        .call_as(MULTI, "whoami", json!({ "company_id": COMPANY_B }))
        .await;
    assert!(!error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["company"]["id"], COMPANY_B);
    assert_eq!(body["company"]["name"], "Armazém Norte");
    assert_eq!(body["connection"]["scope"], "read");
    assert_eq!(body["permissions"], json!(["partner:read"]));
}

#[tokio::test]
async fn a_read_row_refuses_every_write_tool_without_calling_the_api() {
    let (server, seen) = multi().await;
    for (tool, arguments) in [
        (
            "apply_confirmed",
            json!({ "confirmation": "scc_test", "items": [] }),
        ),
        ("party_preview_partners", json!({ "items": [] })),
        ("finance_preview_titles", json!({ "items": [] })),
        ("preview_write", json!({ "items": [] })),
    ] {
        let mut arguments = arguments;
        arguments["company_id"] = json!(COMPANY_B);
        let (error, text) = server.call_as(MULTI, tool, arguments).await;
        assert!(error, "{tool}");
        assert_eq!(text, READ_ONLY, "{tool}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_429_names_the_company() {
    let (server, _) = multi().await;
    let (error, text) = server
        .call_as(
            MULTI,
            "read",
            json!({ "operation_id": "finance_account_list", "company_id": COMPANY_B,
                    "query": { "per_page": 77 } }),
        )
        .await;
    assert!(error);
    assert_eq!(
        text,
        "Muitas solicitações do assistente em Armazém Norte. Tente novamente em instantes."
    );
}

#[tokio::test]
async fn each_company_keeps_its_own_budget_and_an_over_limit_call_costs_no_round_trip() {
    let (server, seen) = multi().await;
    for _ in 0..crate::limits::CALLS_PER_MINUTE {
        let (error, text) = server.call_as(MULTI, "read", read_accounts(COMPANY)).await;
        assert!(!error, "{text}");
    }
    let before = seen.lock().unwrap().len();
    let (error, text) = server.call_as(MULTI, "read", read_accounts(COMPANY)).await;
    assert!(error);
    assert_eq!(text, TOO_MANY);
    assert_eq!(seen.lock().unwrap().len(), before);
    let (error, text) = server
        .call_as(MULTI, "read", read_accounts(COMPANY_B))
        .await;
    assert!(!error, "{text}");
}

#[tokio::test]
async fn failed_picks_spend_the_member_bucket_not_a_company_budget() {
    let (server, _) = multi().await;
    for _ in 0..crate::limits::CALLS_PER_MINUTE {
        let (_, text) = server
            .call_as(
                MULTI,
                "read",
                read_accounts(&uuid::Uuid::now_v7().to_string()),
            )
            .await;
        assert_eq!(text, NOT_IN);
    }
    let (_, text) = server
        .call_as(
            MULTI,
            "read",
            read_accounts(&uuid::Uuid::now_v7().to_string()),
        )
        .await;
    assert_eq!(text, TOO_MANY);
    let (error, text) = server.call_as(MULTI, "read", read_accounts(COMPANY)).await;
    assert!(!error, "{text}");
}

#[tokio::test]
async fn list_companies_and_whoami_spend_the_member_bucket() {
    let (server, _) = multi().await;
    for _ in 0..crate::limits::CALLS_PER_MINUTE / 2 {
        assert!(!server.call_as(MULTI, "list_companies", json!({})).await.0);
        assert!(!server.call_as(MULTI, "whoami", json!({})).await.0);
    }
    assert_eq!(
        server.call_as(MULTI, "list_companies", json!({})).await.1,
        TOO_MANY
    );
    assert_eq!(server.call_as(MULTI, "whoami", json!({})).await.1, TOO_MANY);
    let (error, text) = server.call_as(MULTI, "read", read_accounts(COMPANY)).await;
    assert!(!error, "{text}");
}

#[tokio::test]
async fn a_company_list_missing_id_name_or_owner_fails_closed() {
    let (server, seen) = multi().await;
    let (error, text) = server.call_as(BROKEN, "list_companies", json!({})).await;
    assert!(error, "{text}");
    let (error, text) = server.call_as(BROKEN, "read", read_accounts(COMPANY)).await;
    assert!(error, "{text}");
    assert!(headers_of(&seen, "/accounts").is_empty());
}

#[tokio::test]
async fn whoami_without_a_company_moves_to_the_next_one_when_me_is_a_404() {
    let (server, seen) = multi().await;
    let (error, text) = server.call_as(ME_404, "whoami", json!({})).await;
    assert!(!error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["member"]["name"], "Ana");
    assert_eq!(
        headers_of(&seen, "/me"),
        [Some(COMPANY.to_owned()), Some(COMPANY_B.to_owned())]
    );
}

#[tokio::test]
async fn whoami_without_a_company_stops_after_three_tries_and_says_so() {
    let (server, seen) = multi().await;
    let (error, text) = server.call_as(CROWD, "whoami", json!({})).await;
    assert!(!error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(headers_of(&seen, "/me").len(), 3);
    assert!(body["member"].get("name").is_none());
    assert_eq!(body["note"], "Não foi possível ler os dados do membro.");
    assert!(body["companies"].is_array());
}

#[tokio::test]
async fn several_tool_calls_within_the_ttl_ask_for_the_company_list_once() {
    let (server, seen) = multi().await;
    for company in [COMPANY, COMPANY_B, COMPANY, COMPANY_B] {
        let (error, _) = server.call_as(MULTI, "read", read_accounts(company)).await;
        assert!(!error);
    }
    let (error, _) = server.call_as(MULTI, "list_companies", json!({})).await;
    assert!(!error);
    assert_eq!(headers_of(&seen, "/assistant/companies").len(), 1);
}

#[tokio::test]
async fn the_cached_list_is_per_connection() {
    let (server, seen) = multi().await;
    for token in [MULTI, BOTH] {
        let (error, _) = server.call_as(token, "read", read_accounts(COMPANY)).await;
        assert!(!error);
    }
    assert_eq!(headers_of(&seen, "/assistant/companies").len(), 2);
}

#[tokio::test]
async fn a_run_of_404s_on_a_listed_company_does_not_refetch_the_list() {
    let (server, seen) = multi().await;
    let missing = json!({ "operation_id": "finance_title_get", "company_id": COMPANY,
                          "path": { "id": TITLE } });
    for _ in 0..3 {
        let (error, text) = server.call_as(MULTI, "read", missing.clone()).await;
        assert!(error);
        assert_ne!(text, NOT_IN);
    }
    assert_eq!(headers_of(&seen, "/assistant/companies").len(), 1);
}
