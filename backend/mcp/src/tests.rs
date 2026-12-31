use std::net::SocketAddr;

use axum::Router;
use axum::extract::{Form, Path};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{MethodRouter, get, post};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::config::Config;

mod attach;
mod companies;
mod corrections;
mod default_due;
mod discount_mark;
mod do_not_post;
mod document_links;
mod employee_list;
mod generic;
mod harvest_record;
mod hidden_names;
mod input_arrival;
mod int84_flags;
mod invoices;
mod manual_reversal;
mod missing_reason;
mod negative_balance;
mod negative_balance_qa;
mod negative_manual;
mod not_charged_preview;
mod payroll_note;
mod payroll_records;
mod qa_ac8c;
mod qa_inline_depth;
mod qa_partner_incomplete;
mod qa_running_balance;
mod qa_shortfall_charges;
mod repeated_title;
mod running_balance;
mod salary_settlements;
mod salary_settlements_qa;
mod sale_over_contract;
mod service_contracts;
mod text_mask;
mod text_search;
mod ticket_weight;
mod writes;

const SECRET: &str = "introspection-secret";
const TOKEN: &str = "sca_valid";
const WRITER: &str = "sca_writer";
const FULL: &str = "sca_full";
const USER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000001";
const COMPANY: &str = "0190a8a8-7b1c-7c3e-8f00-000000000002";
const CONNECTION: &str = "0190a8a8-7b1c-7c3e-8f00-000000000003";
const COMPANY_B: &str = "0190a8a8-7b1c-7c3e-8f00-000000000005";
const MULTI: &str = "sca_multi";
const FLAKY: &str = "sca_flaky";
const ABSENT: &str = "sca_absent";
const DOWN: &str = "sca_down";
const ME_404: &str = "sca_me_404";
const CROWD: &str = "sca_crowd";
const BROKEN: &str = "sca_broken";
const BOTH: &str = "sca_both";
const NO_COMPANIES: &str = "sca_no_companies";
const EMPLOYEE: &str = "0190a8a8-7b1c-7c3e-8f00-000000000004";
const INCOMPLETE_PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000014";

async fn listen(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    address
}

static FLAKY_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn authorized(headers: &HeaderMap) -> bool {
    let bearer = headers.get("authorization").and_then(|v| v.to_str().ok());
    [
        TOKEN, WRITER, FULL, MULTI, FLAKY, ABSENT, DOWN, BOTH, BROKEN, ME_404, CROWD,
    ]
    .iter()
    .any(|token| bearer == Some(&format!("Bearer {token}")))
        && headers.get("x-mcp-secret").and_then(|v| v.to_str().ok()) == Some(SECRET)
}

fn fake_api(resource: String) -> Router {
    fake_api_with(
        resource,
        get(|headers: HeaderMap| async move {
            if !authorized(&headers) {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            Json(json!({ "data": [
                { "id": EMPLOYEE, "name": "Funcionário", "document": "11144477735" },
            ], "payroll_record_ids": [], "payroll_category_ids": [] }))
            .into_response()
        }),
    )
}

fn fake_api_with(resource: String, employees: MethodRouter) -> Router {
    Router::new()
        .route(
            "/oauth/introspect",
            post(move |headers: HeaderMap, Form(form): Form<Vec<(String, String)>>| {
                let resource = resource.clone();
                async move {
                    if headers.get("authorization").and_then(|v| v.to_str().ok())
                        != Some(&format!("Bearer {SECRET}"))
                    {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    let token = form.iter().find(|(k, _)| k == "token").map(|(_, v)| v.as_str());
                    let scope = match token {
                        Some(WRITER) => "partners_titles",
                        Some(FULL) => "full",
                        _ => "read",
                    };
                    if token == Some(NO_COMPANIES) {
                        return Json(json!({
                            "active": true, "sub": USER, "connection_id": CONNECTION,
                            "company_id": COMPANY, "scope": "read", "aud": resource,
                        }))
                        .into_response();
                    }
                    if token == Some(CROWD) {
                        let companies: Vec<Value> = std::iter::once(COMPANY.to_owned())
                            .chain((0..4).map(|_| uuid::Uuid::now_v7().to_string()))
                            .map(|id| json!({ "company_id": id, "scope": "read" }))
                            .collect();
                        return Json(json!({
                            "active": true, "sub": USER, "connection_id": CONNECTION,
                            "aud": resource, "companies": companies,
                        }))
                        .into_response();
                    }
                    let multi_tokens = [MULTI, FLAKY, ABSENT, DOWN, BOTH, BROKEN, ME_404];
                    if let Some(token) = token.filter(|t| multi_tokens.contains(t)) {
                        let second = if token == BOTH { "full" } else { "read" };
                        let position = multi_tokens.iter().position(|t| *t == token).unwrap_or_default();
                        let connection = uuid::Uuid::from_u128(0x1000 + position as u128);
                        return Json(json!({
                            "active": true, "sub": USER, "connection_id": connection,
                            "aud": resource,
                            "companies": [
                                { "company_id": COMPANY, "scope": "full" },
                                { "company_id": COMPANY_B, "scope": second },
                            ],
                        }))
                        .into_response();
                    }
                    let aud = match token {
                        Some(TOKEN) | Some(WRITER) | Some(FULL) => resource,
                        Some("sca_other") => "https://other.example.com/mcp".to_owned(),
                        _ => return Json(json!({ "active": false })).into_response(),
                    };
                    Json(json!({
                        "active": true, "sub": USER, "company_id": COMPANY,
                        "connection_id": CONNECTION, "scope": scope, "aud": aud,
                        "companies": [{ "company_id": COMPANY, "scope": scope }],
                    }))
                    .into_response()
                }
            }),
        )
        .route(
            "/me",
            get(|headers: HeaderMap| async move {
                let bearer = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_owned();
                let company = headers.get("x-company-id").and_then(|v| v.to_str().ok());
                if bearer == format!("Bearer {CROWD}")
                    || (bearer == format!("Bearer {ME_404}") && company == Some(COMPANY))
                {
                    return (
                        StatusCode::NOT_FOUND,
                        Json(json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } })),
                    )
                        .into_response();
                }
                Json(json!({ "data": { "name": "Ana", "email": "ana@example.com" } })).into_response()
            }),
        )
        .route(
            "/company",
            get(|headers: HeaderMap| async move {
                if !authorized(&headers) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                let role = if headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    == Some(&format!("Bearer {FULL}"))
                {
                    "owner"
                } else {
                    "restricted"
                };
                Json(json!({ "data": {
                    "name": "Fazenda Boa", "kind": "farm", "document": "11222333000181",
                    "membership": {
                        "role": role,
                        "permissions": ["partner:read"],
                        "effective_permissions": ["partner:read"],
                    },
                    "purge": { "status": "scheduled", "purge_at": "2026-10-29T12:00:00Z", "requested_by_name": "Ana Souza" },
                }}))
                .into_response()
            }),
        )
        .route(
            "/assistant/companies",
            get(|headers: HeaderMap| async move {
                if !authorized(&headers) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                let bearer = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_owned();
                let a = json!({ "id": COMPANY, "name": "Fazenda Boa", "kind": "farm", "scope": "full", "owner": true });
                let b = json!({ "id": COMPANY_B, "name": "Armazém Norte", "kind": "grain_merchant", "scope": "read", "owner": false });
                let data = if bearer == format!("Bearer {DOWN}") {
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                } else if bearer == format!("Bearer {BROKEN}") {
                    vec![json!({ "id": COMPANY, "name": "Fazenda Boa", "kind": "farm" })]
                } else if bearer == format!("Bearer {ABSENT}") {
                    vec![a]
                } else if bearer == format!("Bearer {FLAKY}")
                    && FLAKY_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 1
                {
                    vec![b]
                } else if bearer == format!("Bearer {TOKEN}") || bearer == format!("Bearer {WRITER}") || bearer == format!("Bearer {FULL}") {
                    vec![a]
                } else {
                    vec![a, b]
                };
                Json(json!({ "data": data })).into_response()
            }),
        )
        .route("/assistant/employees", employees)
        .route(
            "/partners",
            get(|| async {
                Json(json!({ "data": [
                    { "id": "p1", "name": "Produtor", "document": "52998224725", "phone": "+5514988887777", "types": ["producer"] },
                    { "id": EMPLOYEE, "name": "Funcionário", "document": "11144477735", "types": ["employee"] },
                ], "meta": { "page": 1, "per_page": 20, "total": 2 } }))
            }),
        )
        .route(
            "/partner-tax-profiles/{partner_id}",
            get(|Path(id): Path<String>| async move {
                Json(json!({ "data": { "partner_id": id, "regime": "produtor_rural" } }))
            }),
        )
        .route(
            "/purchase-requests/person-names",
            get(|| async { Json(json!({ "data": ["Funcionário", "Maria"] })) }),
        )
        .route(
            "/partners/{id}",
            get(|Path(id): Path<String>| async move {
                let types = if id == EMPLOYEE { json!(["employee"]) } else { json!(["producer"]) };
                if id == INCOMPLETE_PARTNER {
                    return Json(json!({ "data": {
                        "id": id, "name": "Sem CPF", "document": null, "person_kind": "individual",
                        "types": types, "phone": "+5514988887777",
                        "phones": [{ "phone": "+5514988887777", "label": null, "is_main": true }],
                        "incomplete": true, "missing_fields": ["document"],
                    } }));
                }
                Json(json!({ "data": {
                    "id": id, "name": "X", "document": "52998224725", "types": types,
                    "phone": "+5514988887777",
                    "phones": [
                        { "phone": "+5514988887777", "label": "Celular do João", "is_main": true },
                        { "phone": "+551432221111", "label": "Casa da mãe", "is_main": false },
                    ],
                } }))
            }),
        )
        .route(
            "/titles",
            get(|| async { "x".repeat(crate::api::MAX_RESPONSE_BYTES + 1) }),
        )
        .route(
            "/commissions",
            get(|| async {
                Json(json!({ "data": [
                    { "id": "c1", "value": "300.00", "broker_id": EMPLOYEE, "broker_name": "Funcionário", "contract_partner_name": "Funcionário" },
                    { "id": "c2", "value": "100.00", "broker_id": "p1", "broker_name": "Produtor", "contract_partner_name": "Produtor" },
                ], "meta": { "page": 1, "per_page": 20, "total": 2 } }))
            }),
        )
        .route(
            "/products",
            get(|| async {
                (StatusCode::FORBIDDEN, Json(json!({ "code": "forbidden", "message": "Você não tem permissão para isso." })))
            }),
        )
}

struct Server {
    url: String,
    client: reqwest::Client,
}

async fn server() -> Server {
    server_with(fake_api).await
}

async fn server_with(fake: impl FnOnce(String) -> Router) -> Server {
    server_over(fake, |_| ()).await
}

async fn server_over(
    fake: impl FnOnce(String) -> Router,
    offer: impl FnOnce(&mut crate::tools::State),
) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let public_url = format!("http://127.0.0.1:{}/mcp", address.port());
    let api = listen(fake(public_url.clone())).await;
    let config = Config::from_lookup(|name| {
        Some(match name {
            "BIND_ADDRESS" => address.to_string(),
            "MCP_PUBLIC_URL" => public_url.clone(),
            "API_INTERNAL_URL" => format!("http://{api}"),
            "API_PUBLIC_URL" => "https://api.example.com".to_owned(),
            "MCP_INTROSPECTION_SECRET" => SECRET.to_owned(),
            _ => return None,
        })
    })
    .unwrap();
    let mut state = crate::state(&config).unwrap();
    offer(&mut state);
    let router = crate::http::router(config, state, CancellationToken::new());
    tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap()
    });
    Server {
        url: public_url,
        client: reqwest::Client::new(),
    }
}

impl Server {
    async fn rpc(&self, token: Option<&str>, method: &str, params: Value) -> reqwest::Response {
        let mut request = self
            .client
            .post(&self.url)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-06-18")
            .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        request.send().await.unwrap()
    }

    async fn call(&self, tool: &str, arguments: Value) -> (bool, String) {
        self.call_as(TOKEN, tool, arguments).await
    }

    async fn call_as(&self, token: &str, tool: &str, mut arguments: Value) -> (bool, String) {
        let writing = matches!(tool, "preview_write" | "apply_confirmed")
            || crate::writes::WRITE_TOOLS.iter().any(|t| t.name == tool);
        if writing && arguments.get("company_id").is_none() {
            arguments["company_id"] = json!(COMPANY);
        }
        self.call_raw_as(token, tool, arguments).await
    }

    async fn call_raw_as(&self, token: &str, tool: &str, arguments: Value) -> (bool, String) {
        let response = self
            .rpc(
                Some(token),
                "tools/call",
                json!({ "name": tool, "arguments": arguments }),
            )
            .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body: Value = response.json().await.unwrap();
        let result = &body["result"];
        (
            result["isError"].as_bool().unwrap_or(false),
            result["content"]
                .as_array()
                .and_then(|blocks| blocks.last())
                .and_then(|block| block["text"].as_str())
                .unwrap_or_default()
                .to_owned(),
        )
    }
}

#[tokio::test]
async fn a_call_without_a_token_gets_401_with_the_resource_metadata() {
    let server = server().await;
    let response = server.rpc(None, "tools/list", json!({})).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let challenge = response.headers()["www-authenticate"]
        .to_str()
        .unwrap()
        .to_owned();
    let metadata_url = server
        .url
        .replace("/mcp", "/.well-known/oauth-protected-resource/mcp");
    assert_eq!(
        challenge,
        format!("Bearer resource_metadata=\"{metadata_url}\", scope=\"read full\"")
    );

    let metadata: Value = server
        .client
        .get(&metadata_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(metadata["resource"], server.url);
    assert_eq!(
        metadata["authorization_servers"],
        json!(["https://api.example.com"])
    );
    assert_eq!(metadata["scopes_supported"], json!(["read", "full"]));
}

#[tokio::test]
async fn an_inactive_token_or_another_audience_gets_401_invalid_token() {
    let server = server().await;
    for token in [
        "sca_revoked",
        "sca_other",
        "0190a8a8-7b1c-7c3e-8f00-000000000000.secret",
    ] {
        let response = server.rpc(Some(token), "tools/list", json!({})).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{token}");
        let challenge = response.headers()["www-authenticate"].to_str().unwrap();
        assert!(challenge.contains("error=\"invalid_token\""), "{token}");
    }
}

#[tokio::test]
async fn lists_the_read_only_tools() {
    let server = server().await;
    let body: Value = server
        .rpc(Some(TOKEN), "tools/list", json!({}))
        .await
        .json()
        .await
        .unwrap();
    let tools = body["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "whoami",
            "list_companies",
            "list_read_operations",
            "read",
            "list_operations",
            "describe_operation"
        ]
    );
    assert!(
        tools
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == true)
    );
}

#[tokio::test]
async fn whoami_names_the_member_company_and_connection_without_personal_data() {
    let server = server().await;
    let (is_error, text) = server
        .call("whoami", json!({ "company_id": COMPANY }))
        .await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["member"], json!({ "id": USER, "name": "Ana" }));
    assert_eq!(body["company"]["name"], "Fazenda Boa");
    assert_eq!(
        body["connection"],
        json!({ "id": CONNECTION, "scope": "read" })
    );
    assert!(!text.contains("ana@example.com") && !text.contains("11222333000181"));
}

#[tokio::test]
async fn list_read_operations_follows_the_permissions_and_company_kind() {
    let server = server().await;
    let (is_error, text) = server.call("list_read_operations", json!({})).await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    let ids: Vec<_> = body["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| op["operation_id"].as_str().unwrap().to_owned())
        .collect();
    assert!(ids.contains(&"party_partner_list".to_owned()));
    assert!(!ids.contains(&"finance_title_list".to_owned()));
    assert!(ids.contains(&"tasks_task_get".to_owned()));
    assert!(ids.contains(&"tasks_observation_get".to_owned()));
    assert!(!ids.contains(&"tasks_task_list".to_owned()));
    assert!(
        !ids.iter()
            .any(|id| id.starts_with("weighing_") || id.starts_with("staff_"))
    );
}

#[tokio::test]
async fn the_lists_and_whoami_follow_what_a_permission_brings_too() {
    let server = server_with(|resource| {
        Router::new()
            .route(
                "/company",
                get(|| async {
                    Json(json!({ "data": { "kind": "farm", "membership": {
                        "role": "restricted",
                        "permissions": ["title_without_salary:read"],
                        "effective_permissions": ["title:read", "title_without_salary:read"],
                    } } }))
                }),
            )
            .fallback_service(fake_api(resource))
    })
    .await;

    let (is_error, text) = server.call("list_read_operations", json!({})).await;

    assert!(!is_error, "{text}");
    assert!(text.contains("\"finance_title_list\""), "{text}");
    assert!(!text.contains("\"party_partner_list\""), "{text}");

    let (is_error, text) = server
        .call("whoami", json!({ "company_id": COMPANY }))
        .await;

    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        body["permissions"],
        json!(["title:read", "title_without_salary:read"])
    );
}

#[tokio::test]
async fn read_drops_employees_and_personal_fields_from_lists() {
    let server = server().await;
    let (is_error, text) = server
        .call(
            "read",
            json!({ "operation_id": "party_partner_list", "query": { "per_page": 20 } }),
        )
        .await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        body["data"],
        json!([{ "id": "p1", "name": "Produtor", "types": ["producer"] }])
    );
}

#[tokio::test]
async fn read_refuses_employee_partners_and_staff() {
    let server = server().await;
    let refused = [
        json!({ "operation_id": "party_partner_get", "path": { "id": EMPLOYEE } }),
        json!({ "operation_id": "party_partner_list", "query": { "type": "employee" } }),
        json!({ "operation_id": "staff_employee_list" }),
        json!({ "operation_id": "finance_employee_payment_list" }),
    ];
    for arguments in refused {
        let (is_error, _) = server.call("read", arguments.clone()).await;
        assert!(is_error, "{arguments}");
    }
}

#[tokio::test]
async fn read_of_one_record_keeps_what_the_screen_shows() {
    let server = server().await;
    let (is_error, text) = server
        .call("read", json!({ "operation_id": "party_partner_get", "path": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000009" } }))
        .await;
    assert!(!is_error, "{text}");
    assert!(text.contains("52998224725"));
}

#[tokio::test]
async fn read_of_one_partner_shows_the_phones_but_never_their_labels() {
    let server = server().await;
    let (is_error, text) = server
        .call("read", json!({ "operation_id": "party_partner_get", "path": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000009" } }))
        .await;
    assert!(!is_error, "{text}");
    assert!(text.contains("+5514988887777"), "{text}");
    assert!(text.contains("+551432221111"), "{text}");
    assert!(!text.contains("Celular do João"), "{text}");
    assert!(!text.contains("Casa da mãe"), "{text}");
    assert!(!text.contains("label"), "{text}");
}

#[tokio::test]
async fn read_refuses_an_answer_over_one_megabyte() {
    let server = server().await;
    let (is_error, text) = server
        .call("read", json!({ "operation_id": "finance_title_list" }))
        .await;
    assert!(is_error);
    assert_eq!(text, "Peça uma página menor.");
}

#[tokio::test]
async fn read_passes_the_api_error_message() {
    let server = server().await;
    let (is_error, text) = server
        .call("read", json!({ "operation_id": "inventory_product_list" }))
        .await;
    assert!(is_error);
    assert_eq!(text, "Você não tem permissão para isso.");
}

#[tokio::test]
async fn calls_above_the_limit_get_the_pt_br_message() {
    let server = server().await;
    for _ in 0..crate::limits::CALLS_PER_MINUTE {
        let (is_error, text) = server.call("whoami", json!({})).await;
        assert!(!is_error, "{text}");
    }
    let (is_error, text) = server.call("whoami", json!({})).await;
    assert!(is_error);
    assert_eq!(
        text,
        "Muitas solicitações do assistente. Tente novamente em instantes."
    );
}

#[tokio::test]
async fn initialize_advertises_tools() {
    let server = server().await;
    let params = json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": { "name": "claude", "version": "1" },
    });
    let body: Value = server
        .rpc(Some(TOKEN), "initialize", params)
        .await
        .json()
        .await
        .unwrap();
    assert!(
        body["result"]["capabilities"]["tools"].is_object(),
        "{body}"
    );
}

#[test]
fn depends_on_no_database_or_module_crate() {
    let manifest = include_str!("../Cargo.toml");
    let dependencies = manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .split("\n[")
        .next()
        .unwrap();
    for forbidden in [
        "sqlx",
        "shared_kernel",
        "audit",
        "auth",
        "data_export",
        "drying",
        "finance",
        "fiscal",
        "inventory",
        "notification",
        "party",
        "procurement",
        "staff",
        "tasks",
        "weighing",
    ] {
        assert!(
            !dependencies.lines().any(|line| line.starts_with(forbidden)),
            "{forbidden}"
        );
    }
}

#[tokio::test]
async fn a_full_scope_never_reads_or_writes_employees_punches_or_payroll() {
    let server = server().await;
    for operation_id in [
        "staff_employee_list",
        "staff_employee_get",
        "staff_time_punch_list",
        "staff_time_sheet_get",
        "staff_time_sheet_day",
        "payroll_run_list",
        "payroll_run_get",
        "payroll_charges_get",
        "finance_employee_payment_list",
    ] {
        let (is_error, text) = server
            .call_as(FULL, "read", json!({ "operation_id": operation_id }))
            .await;
        assert!(is_error, "{operation_id}");
        assert_eq!(text, crate::privacy::EMPLOYEE_DATA, "{operation_id}");
    }
    for operation_id in [
        "staff_employee_register",
        "staff_employee_update",
        "staff_employee_terminate",
        "staff_employee_remove",
        "staff_time_punch_add",
        "staff_time_sheet_close",
        "payroll_run_record",
    ] {
        let (is_error, text) = server
            .call_as(
                FULL,
                "preview_write",
                json!({ "items": [{ "operation_id": operation_id, "path_params": {}, "body": {} }] }),
            )
            .await;
        assert!(is_error, "{operation_id}");
        assert!(
            text.contains(crate::privacy::EMPLOYEE_DATA),
            "{operation_id}: {text}"
        );
    }
}

#[tokio::test]
async fn a_full_scope_filters_employee_partners_like_a_read_one() {
    let server = server().await;
    let (is_error, text) = server
        .call_as(
            FULL,
            "read",
            json!({ "operation_id": "party_partner_list", "query": { "per_page": 20 } }),
        )
        .await;
    assert!(!is_error, "{text}");
    assert!(
        !text.contains(EMPLOYEE) && !text.contains("Funcionário"),
        "{text}"
    );
    for arguments in [
        json!({ "operation_id": "party_partner_get", "path": { "id": EMPLOYEE } }),
        json!({ "operation_id": "party_partner_list", "query": { "type": "employee" } }),
        json!({ "operation_id": "finance_title_list", "query": { "partner_id": EMPLOYEE } }),
        json!({ "operation_id": "finance_commission_list", "query": { "broker_id": EMPLOYEE } }),
    ] {
        let (is_error, _) = server.call_as(FULL, "read", arguments.clone()).await;
        assert!(is_error, "{arguments}");
    }
    let (is_error, text) = server
        .call_as(
            FULL,
            "read",
            json!({ "operation_id": "finance_commission_list" }),
        )
        .await;
    assert!(!is_error, "{text}");
    assert!(
        !text.contains(EMPLOYEE) && !text.contains("Funcionário"),
        "{text}"
    );
    let (is_error, text) = server
        .call_as(
            FULL,
            "preview_write",
            json!({ "items": [{ "operation_id": "party_partner_update",
                "path_params": { "id": EMPLOYEE }, "body": { "name": "Outro" } }] }),
        )
        .await;
    assert!(is_error, "{text}");
}

#[tokio::test]
async fn rows_of_an_employee_keep_the_amounts_without_the_partner() {
    let server = server().await;
    let (is_error, text) = server
        .call("read", json!({ "operation_id": "finance_commission_list" }))
        .await;
    assert!(!is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["data"][0], json!({ "id": "c1", "value": "300.00" }));
    assert_eq!(body["data"][1]["broker_name"], "Produtor");
    assert!(!text.contains(EMPLOYEE) && !text.contains("Funcionário"));
}

#[tokio::test]
async fn reads_about_an_employee_partner_are_refused() {
    let server = server().await;
    let refused = [
        json!({ "operation_id": "fiscal_partner_tax_profile_get", "path": { "partner_id": EMPLOYEE } }),
        json!({ "operation_id": "finance_producer_withholding_get", "path": { "producer_id": EMPLOYEE } }),
        json!({ "operation_id": "finance_title_list", "query": { "partner_id": EMPLOYEE } }),
        json!({ "operation_id": "finance_commission_list", "query": { "broker_id": EMPLOYEE } }),
    ];
    for arguments in refused {
        let (is_error, text) = server.call("read", arguments.clone()).await;
        assert!(is_error, "{arguments}");
        assert_eq!(text, crate::privacy::UNAVAILABLE);
    }
}

fn openapi() -> Value {
    serde_json::from_str(crate::catalog::OPENAPI).unwrap()
}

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

#[test]
fn b5_tasks_people_are_member_or_employee_and_partners_individual_or_company() {
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    let people = json!(["member", "employee"]);
    let partner_kinds = json!(["individual", "company"]);
    let shown = |id: &str| {
        let mut found = Vec::new();
        enums(&catalog.get(id).unwrap().describe_full(), &mut found);
        found
    };
    let list = catalog.get("tasks_task_list").unwrap();
    let responsible_kind = list
        .params
        .iter()
        .find(|param| param.name == "responsible_kind")
        .unwrap();
    assert_eq!(responsible_kind.schema["enum"], people);
    for id in [
        "tasks_task_list",
        "tasks_task_register",
        "tasks_task_update",
        "tasks_sector_register",
        "tasks_sector_update",
        "tasks_observation_register",
        "tasks_observation_update",
    ] {
        let found = shown(id);
        assert!(!found.contains(&partner_kinds), "{id}: {found:?}");
    }
    for id in ["party_partner_register", "party_partner_update"] {
        let operation = catalog.get(id).unwrap();
        let body = operation.body.as_ref().unwrap();
        let mut person_kind = Vec::new();
        enums(&body["properties"]["person_kind"], &mut person_kind);
        assert_eq!(person_kind, vec![partner_kinds.clone()], "{id}: {body}");
        assert!(!shown(id).contains(&people), "{id}");
    }
    let mut legacy = Vec::new();
    enums(&crate::writes::PARTNERS.input_schema(), &mut legacy);
    assert!(legacy.contains(&partner_kinds), "{legacy:?}");
    assert!(!legacy.contains(&people), "{legacy:?}");
}

#[test]
fn every_offered_read_is_a_json_get_of_the_openapi_or_a_post_read_tool() {
    let doc = openapi();
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    let mut posts = Vec::new();
    for operation in catalog
        .operations()
        .filter(|operation| operation.is_post_read())
    {
        let item = &doc["paths"][&operation.path]["post"];
        assert_eq!(item["operationId"], operation.id.as_str());
        assert!(
            item["requestBody"]["content"]["application/json"].is_object(),
            "{}",
            operation.id
        );
        posts.push(operation.id.as_str());
    }
    assert_eq!(posts, crate::catalog::POST_READ_TOOLS);
    for operation in catalog
        .operations()
        .filter(|operation| !operation.is_write() && !operation.is_post_read())
    {
        let item = &doc["paths"][&operation.path];
        assert_eq!(item["get"]["operationId"], operation.id.as_str());
        assert!(
            item["get"]["responses"]["200"]["content"]["application/json"].is_object(),
            "{}",
            operation.id
        );
        for method in ["post", "put", "patch", "delete"] {
            assert_ne!(item[method]["operationId"], operation.id.as_str());
        }
    }
}

#[test]
fn every_get_without_a_json_answer_and_every_staff_or_secret_module_is_out() {
    let doc = openapi();
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    let mut checked = 0;
    for (path, item) in doc["paths"].as_object().unwrap() {
        let Some(id) = item["get"]["operationId"].as_str() else {
            continue;
        };
        let content = &item["get"]["responses"]["200"]["content"];
        let json = content["application/json"].is_object();
        let tag = item["get"]["tags"][0].as_str().unwrap_or_default();
        let secret = ["staff", "auth", "audit", "data_export"].contains(&tag)
            || path.starts_with("/employee")
            || path.starts_with("/time-")
            || path.contains("attachment")
            || path.contains("download")
            || path.contains("payment-account")
            || path.contains("/members");
        if !json {
            assert!(catalog.get(id).is_none(), "{id} {path} is reachable");
        }
        if !json || secret {
            for scope in ["read", "partners_titles"] {
                assert!(
                    !catalog.reachable(scope).any(|operation| operation.id == id),
                    "{id} {path} is reachable by {scope}"
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 10, "{checked}");
}

#[test]
fn every_placeholder_of_an_offered_path_is_a_path_parameter() {
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    for operation in catalog.operations() {
        for placeholder in operation.path.split('{').skip(1) {
            let name = placeholder.split('}').next().unwrap();
            assert!(
                operation
                    .params
                    .iter()
                    .any(|param| param.location == "path" && param.name == name && param.required),
                "{} {name}",
                operation.id
            );
        }
    }
}

#[test]
fn path_and_query_values_cannot_escape_or_change_type() {
    let catalog = crate::catalog::Catalog::embedded().unwrap();
    let report = catalog.get("tasks_daily_report_get").unwrap();
    for value in [
        json!(".."),
        json!("."),
        json!(""),
        json!("a/b"),
        json!("..%2f"),
        json!("%2e%2e"),
        json!("a?b=1"),
        json!("a#b"),
        json!("a\\b"),
        json!(" "),
        json!({ "x": 1 }),
        json!(["2026-01-01"]),
    ] {
        let path = json!({ "date": value });
        assert!(
            report
                .build_request(path.as_object().unwrap(), &serde_json::Map::new())
                .is_err(),
            "{value}"
        );
    }
    let get = catalog.get("party_partner_get").unwrap();
    for value in [json!("p1"), json!(1), json!(true), json!("../me")] {
        let path = json!({ "id": value });
        assert!(
            get.build_request(path.as_object().unwrap(), &serde_json::Map::new())
                .is_err(),
            "{value}"
        );
    }
    let list = catalog.get("party_partner_list").unwrap();
    for query in [
        json!({ "per_page": "1.5" }),
        json!({ "per_page": "abc" }),
        json!({ "per_page": 0 }),
        json!({ "page": [1] }),
        json!({ "type": ["producer"] }),
        json!({ "type": { "x": 1 } }),
    ] {
        assert!(
            list.build_request(&serde_json::Map::new(), query.as_object().unwrap())
                .is_err(),
            "{query}"
        );
    }
    let path = json!({ "id": "x" });
    assert!(
        list.build_request(path.as_object().unwrap(), &serde_json::Map::new())
            .is_err()
    );
}

#[tokio::test]
async fn read_is_refused_when_the_employee_lookup_fails() {
    for status in [StatusCode::INTERNAL_SERVER_ERROR, StatusCode::FORBIDDEN] {
        let failing = server_with(move |resource| {
            fake_api_with(resource, get(move || async move { status }))
        })
        .await;
        let (is_error, _) = failing
            .call("read", json!({ "operation_id": "finance_commission_list" }))
            .await;
        assert!(is_error, "{status}");
    }
}

#[tokio::test]
async fn read_refuses_an_unknown_operation_and_malformed_arguments_in_pt_br() {
    let server = server().await;
    for (arguments, message) in [
        (
            json!({ "operation_id": "party_partner_create" }),
            "Operação não disponível para o assistente.",
        ),
        (
            json!({ "operation_id": "staff_time_punch_list" }),
            crate::privacy::EMPLOYEE_DATA,
        ),
        (json!({}), "Informe operation_id."),
        (
            json!({ "operation_id": "party_partner_list", "query": "per_page=1" }),
            "query deve ser um objeto.",
        ),
        (
            json!({ "operation_id": "party_partner_get", "path": { "id": "../members" } }),
            "Valor inválido para id.",
        ),
    ] {
        let (is_error, text) = server.call("read", arguments.clone()).await;
        assert!(is_error, "{arguments}");
        assert_eq!(text, message, "{arguments}");
    }
}

type Captured = std::sync::Mutex<std::collections::HashMap<std::thread::ThreadId, Vec<u8>>>;

static CAPTURED: std::sync::OnceLock<&'static Captured> = std::sync::OnceLock::new();

struct Logs;

impl std::io::Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if let Some(captured) = CAPTURED.get() {
            captured
                .lock()
                .unwrap()
                .entry(std::thread::current().id())
                .or_default()
                .extend_from_slice(bytes);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn capture_logs() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        CAPTURED.get_or_init(|| Box::leak(Box::default()));
        tracing::subscriber::set_global_default(
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::INFO)
                .with_ansi(false)
                .with_writer(|| Logs)
                .finish(),
        )
        .unwrap();
    });
}

#[tokio::test]
async fn logs_hold_no_token_argument_or_answer() {
    capture_logs();
    let server = server().await;
    server.call("whoami", json!({})).await;
    server
        .call(
            "read",
            json!({ "operation_id": "party_partner_list", "query": { "search": "buscasigilosa" } }),
        )
        .await;
    server
        .call(
            "read",
            json!({ "operation_id": "party_partner_get", "path": { "id": "0190a8a8-7b1c-7c3e-8f00-000000000009" } }),
        )
        .await;
    let captured = CAPTURED
        .get()
        .unwrap()
        .lock()
        .unwrap()
        .remove(&std::thread::current().id())
        .unwrap_or_default();
    let text = String::from_utf8(captured).unwrap();
    assert!(text.contains("tool call"), "{text}");
    for leaked in [
        TOKEN,
        SECRET,
        "Ana",
        "Fazenda Boa",
        "Produtor",
        "52998224725",
        "per_page",
        "buscasigilosa",
        "0190a8a8-7b1c-7c3e-8f00-000000000009",
    ] {
        assert!(!text.contains(leaked), "{leaked} in {text}");
    }
}

#[tokio::test]
async fn defect_an_employee_id_in_another_spelling_is_still_refused() {
    let server = server().await;
    for id in [EMPLOYEE.to_uppercase(), EMPLOYEE.replace('-', "")] {
        let (is_error, text) = server
            .call(
                "read",
                json!({ "operation_id": "fiscal_partner_tax_profile_get", "path": { "partner_id": id } }),
            )
            .await;
        assert!(is_error, "{id}: {text}");
        assert_eq!(text, crate::privacy::UNAVAILABLE, "{id}");
    }
}

#[tokio::test]
async fn defect_name_suggestions_are_not_offered() {
    let server = server().await;
    let (is_error, text) = server
        .call(
            "read",
            json!({ "operation_id": "procurement_purchase_request_person_names" }),
        )
        .await;
    assert!(is_error, "{text}");
    assert_eq!(text, "Operação não disponível para o assistente.");
}

#[tokio::test]
async fn read_is_refused_when_the_employee_lookup_has_no_list() {
    let server = server_with(|resource| {
        fake_api_with(
            resource,
            get(|| async { Json(json!({ "data": { "id": "p1" } })) }),
        )
    })
    .await;
    let (is_error, _) = server
        .call("read", json!({ "operation_id": "finance_commission_list" }))
        .await;
    assert!(is_error);
}

#[tokio::test]
async fn an_address_over_its_failure_budget_is_refused_without_a_token_but_serves_a_valid_one() {
    let server = server().await;
    for _ in 0..crate::limits::CALLS_PER_MINUTE {
        let response = server
            .rpc(Some("sca_revoked"), "tools/list", json!({}))
            .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    let response = server.rpc(None, "tools/list", json!({})).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let response = server
        .rpc(Some("not-a-token"), "tools/list", json!({}))
        .await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let response = server.rpc(Some(TOKEN), "tools/list", json!({})).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_bearer_scheme_is_case_insensitive() {
    let server = server().await;
    let response = server
        .client
        .post(&server.url)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("authorization", format!("bearer {TOKEN}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
fn an_identity_debug_hides_the_token() {
    let identity = crate::api::Identity {
        token: TOKEN.to_owned(),
        user_id: uuid::Uuid::nil(),
        company_id: uuid::Uuid::nil(),
        connection_id: uuid::Uuid::nil(),
        scope: "read".to_owned(),
        companies: Default::default(),
    };
    assert!(!format!("{identity:?}").contains(TOKEN));
}

#[tokio::test]
async fn an_employee_id_in_braces_or_as_urn_is_still_refused() {
    let server = server().await;
    for id in [
        format!("{{{EMPLOYEE}}}"),
        format!("urn:uuid:{}", EMPLOYEE.to_uppercase()),
    ] {
        let (is_error, text) = server
            .call(
                "read",
                json!({ "operation_id": "fiscal_partner_tax_profile_get", "path": { "partner_id": id } }),
            )
            .await;
        assert!(is_error, "{id}: {text}");
        assert_eq!(text, crate::privacy::UNAVAILABLE, "{id}");
    }
}

#[tokio::test]
async fn a_search_by_an_employee_name_or_document_in_any_spelling_is_refused() {
    let server = server().await;
    for search in [
        json!("FUNCIONARIO"),
        json!("funcionário"),
        json!("Funcion\u{e1}rio"),
        json!("111.444.777-35"),
        json!("111 444 777 35"),
        json!(11144477735_u64),
    ] {
        let (is_error, text) = server
            .call(
                "read",
                json!({ "operation_id": "party_partner_list", "query": { "search": search } }),
            )
            .await;
        assert!(is_error, "{search}: {text}");
        assert_eq!(text, crate::privacy::UNAVAILABLE, "{search}");
    }
    let (is_error, text) = server
        .call(
            "read",
            json!({ "operation_id": "party_partner_list", "query": { "search": "Funcionários" } }),
        )
        .await;
    assert!(!is_error, "{text}");
}

#[tokio::test]
async fn requests_without_authorization_never_use_the_address_budget() {
    let server = server().await;
    for _ in 0..crate::limits::CALLS_PER_MINUTE + 5 {
        let response = server.rpc(None, "tools/list", json!({})).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(
            !response
                .headers()
                .get("www-authenticate")
                .unwrap()
                .to_str()
                .unwrap()
                .contains("invalid_token")
        );
    }
    let response = server
        .rpc(Some("not-a-token"), "tools/list", json!({}))
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_rejected_token_is_introspected_once_within_the_minute() {
    static INTROSPECTIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let server = server_with(|resource| {
        fake_api(resource).layer(axum::middleware::from_fn(
            |request: axum::extract::Request, next: axum::middleware::Next| async move {
                if request.uri().path() == "/oauth/introspect" {
                    INTROSPECTIONS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                next.run(request).await
            },
        ))
    })
    .await;
    for _ in 0..3 {
        let response = server
            .rpc(Some("sca_garbage"), "tools/list", json!({}))
            .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(INTROSPECTIONS.load(std::sync::atomic::Ordering::SeqCst), 1);
    let response = server.rpc(Some(TOKEN), "tools/list", json!({})).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
fn an_employee_name_without_letters_does_not_break_the_argument_check() {
    let mut employees = crate::privacy::Employees::default();
    employees.add(&[json!({ "id": "e1", "name": "-", "types": ["employee"] })]);
    let args = json!({ "q": "soja" });
    assert!(!employees.mentioned_in(args.as_object().unwrap()));
}

#[tokio::test]
async fn a_read_answers_when_an_employee_name_has_no_letters() {
    let server = server_with(|resource| {
        fake_api_with(
            resource,
            get(|| async {
                Json(json!({
                    "data": [{ "id": EMPLOYEE, "name": "..." }],
                    "payroll_record_ids": [], "payroll_category_ids": [],
                }))
            }),
        )
    })
    .await;
    let (_, text) = server
        .call(
            "read",
            json!({ "operation_id": "party_partner_list", "query": { "search": "soja" } }),
        )
        .await;
    assert!(!text.is_empty());
}

fn state_with(flag: &str, value: Option<&str>) -> crate::tools::State {
    let config = Config::from_lookup(|name| {
        Some(match name {
            "BIND_ADDRESS" => "127.0.0.1:0".to_owned(),
            "MCP_PUBLIC_URL" => "https://mcp.example.com/mcp".to_owned(),
            "API_INTERNAL_URL" => "http://127.0.0.1:1".to_owned(),
            "API_PUBLIC_URL" => "https://api.example.com".to_owned(),
            "MCP_INTROSPECTION_SECRET" => SECRET.to_owned(),
            name if name == flag => value?.to_owned(),
            _ => return None,
        })
    })
    .unwrap();
    crate::state(&config).unwrap()
}

fn state_with_cameras(cameras: Option<&str>) -> crate::tools::State {
    state_with("FEATURE_CAMERAS", cameras)
}

fn service_contract_operations(state: &crate::tools::State) -> Vec<String> {
    state
        .catalog
        .operations()
        .filter(|operation| {
            operation.id.starts_with("finance_service_") || operation.path.starts_with("/service-")
        })
        .map(|operation| operation.id.clone())
        .collect()
}

#[test]
fn the_assistant_always_offers_the_service_contract_operations() {
    let state = state_with_cameras(None);

    let operations = service_contract_operations(&state);

    assert_eq!(operations.len(), 16, "{operations:?}");
    assert!(
        state
            .catalog
            .read_at("/service-contracts", "read")
            .is_some()
    );
}

fn camera_operations(state: &crate::tools::State) -> Vec<String> {
    state
        .catalog
        .operations()
        .filter(|operation| {
            operation.module == "monitoring" || operation.path.starts_with("/cameras")
        })
        .map(|operation| operation.id.clone())
        .collect()
}

#[test]
fn the_assistant_offers_no_camera_operation_while_the_cameras_flag_is_off() {
    for cameras in [None, Some("false")] {
        let state = state_with_cameras(cameras);
        assert_eq!(
            camera_operations(&state),
            Vec::<String>::new(),
            "{cameras:?}"
        );
        for scope in ["read", "full"] {
            assert!(
                state.catalog.read_at("/cameras", scope).is_none(),
                "{scope}"
            );
        }
        assert!(state.catalog.get("party_partner_list").is_some());
    }
}

#[test]
fn the_assistant_offers_the_camera_reads_while_the_cameras_flag_is_on() {
    let state = state_with_cameras(Some("true"));

    let operations = camera_operations(&state);

    assert!(
        operations.contains(&"monitoring_camera_list".to_owned()),
        "{operations:?}"
    );
    assert!(
        operations.contains(&"monitoring_camera_get".to_owned()),
        "{operations:?}"
    );
    assert!(state.catalog.read_at("/cameras", "read").is_some());
}

#[tokio::test]
async fn no_tool_lists_describes_or_reads_a_camera_operation_while_the_cameras_flag_is_off() {
    let server = server().await;

    let (is_error, listed) = server.call("list_read_operations", json!({})).await;
    assert!(!is_error, "{listed}");
    assert!(!listed.contains("monitoring_camera"), "{listed}");
    let (is_error, listed) = server.call("list_operations", json!({})).await;
    assert!(!is_error, "{listed}");
    assert!(!listed.contains("monitoring_camera"), "{listed}");

    for tool in ["describe_operation", "read"] {
        for operation_id in ["monitoring_camera_list", "monitoring_camera_get"] {
            let (is_error, text) = server
                .call(tool, json!({ "operation_id": operation_id }))
                .await;
            assert!(is_error, "{tool} {operation_id}");
            assert_eq!(
                text, "Operação não disponível para o assistente.",
                "{tool} {operation_id}"
            );
        }
    }
}

#[test]
fn no_camera_write_route_is_offered_while_the_cameras_flag_is_off() {
    let off = state_with_cameras(None);
    let on = state_with_cameras(Some("true"));
    let camera = "/cameras/0196f0a0-0000-7000-8000-000000000000";

    for scope in ["read", "full"] {
        for (method, path) in [
            ("POST", "/cameras".to_string()),
            ("PATCH", camera.to_string()),
            ("DELETE", camera.to_string()),
            ("POST", format!("{camera}/rotate-key")),
            ("POST", format!("{camera}/viewer-tokens")),
        ] {
            assert!(
                !off.catalog.write_route(method, &path, scope),
                "{scope} {method} {path}"
            );
            assert!(
                !on.catalog.write_route(method, &path, scope),
                "{scope} {method} {path}"
            );
        }
    }
}
