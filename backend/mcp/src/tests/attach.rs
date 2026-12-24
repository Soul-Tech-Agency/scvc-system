//! ADR 0023 Decisions 4 and 6: the attach link tool and the preview of
//! `finance_document_link`, against a fake API built from the contract fragment
//! `docs/adr/0023-assistant-document-upload.openapi.yaml`.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, RawQuery};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use serde_json::{Map, Value, json};

use super::{
    COMPANY, COMPANY_B, CONNECTION, EMPLOYEE, FULL, MULTI, SECRET, TOKEN, USER, WRITER, fake_api,
    listen, server_with,
};
use crate::api::{CompanyScope, Identity};
use crate::attach::NOT_FOUND;
use crate::config::Config;
use crate::tools::Assistant;

const PARTNER: &str = "9c2a7e10-1b3d-4c5e-8f60-7a8b9c0d1e2f";
const OK_1: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f51";
const OK_2: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f52";
const LINKED: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f53";
const REVERSED: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f54";
const FULL_ONE: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f55";
const MISSING: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f56";
const OF_EMPLOYEE: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f57";
const OFFSET: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f58";
const PAYROLL: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f59";
const NO_PARTNERS: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f61";
const NULL_PARTNERS: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f62";
const UNEXPECTED: &str = "O sistema respondeu algo inesperado.";
const FORBIDDEN_ONE: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f60";
const CONTRACT: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c51";
const CONTRACT_BUYER: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c52";
const TITLE: &str = "3f4e5d6c-7b8a-4c9d-8e1f-0a1b2c3d4e51";
const DOCUMENT: &str = "7d000000-0000-4000-8000-000000000001";
const HIDDEN_DOCUMENT: &str = "7d000000-0000-4000-8000-000000000002";
const REVERSED_MESSAGE: &str = "Esta baixa foi estornada: não recebe novos documentos.";
const FULL_MESSAGE: &str =
    "Este destino já tem 10 documentos. Desvincule um antes de anexar outro.";
const FORBIDDEN_MESSAGE: &str = "Você não tem permissão para anexar arquivos nesta baixa.";

/// What the fake API saw: (path, query, X-Company-Id).
type Seen = Arc<Mutex<Vec<(String, String, Option<String>)>>>;

fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| value.replace("%2C", ","))
    })
}

fn target(kind: &str, id: &str) -> Value {
    let state = match id {
        REVERSED => "reversed",
        FULL_ONE => "full",
        MISSING | PAYROLL => "not_found",
        _ => "ok",
    };
    if state == "not_found" {
        return json!({
            "id": id, "state": state, "message": null, "offset": null,
            "documents_count": null, "limit": 10, "partner_ids": [], "label": null,
        });
    }
    let message = match state {
        "reversed" => json!(REVERSED_MESSAGE),
        "full" => json!(FULL_MESSAGE),
        _ => Value::Null,
    };
    let partners = match id {
        OF_EMPLOYEE => json!([EMPLOYEE]),
        CONTRACT_BUYER => json!([PARTNER, EMPLOYEE.to_uppercase()]),
        _ => json!([PARTNER]),
    };
    let label = match kind {
        "title" => json!({ "kind": "payable", "description": "Energia", "partner_name": "Copel" }),
        "contract" => {
            json!({ "kind": "sale", "number": "004/2026", "status": "open", "partner_name": "Agro Comércio" })
        }
        _ => json!({
            "net": 5_000_000, "settled_on": "2026-10-03", "installment_number": 2,
            "title_id": TITLE, "title_kind": "receivable",
            "title_description": "Venda soja RK", "partner_name": "RK",
        }),
    };
    let mut found = json!({
        "id": id, "state": state, "message": message,
        "offset": if kind == "settlement" { json!(id == OFFSET) } else { Value::Null },
        "documents_count": 1, "limit": 10, "partner_ids": partners, "label": label,
    });
    match id {
        NO_PARTNERS => {
            if let Some(found) = found.as_object_mut() {
                found.remove("partner_ids");
            }
        }
        NULL_PARTNERS => found["partner_ids"] = Value::Null,
        _ => {}
    }
    found
}

fn attach_targets(query: &str, company: Option<&str>) -> axum::response::Response {
    let kind = query_value(query, "target").unwrap_or_default();
    let ids: Vec<String> = query_value(query, "ids")
        .unwrap_or_default()
        .split(',')
        .map(str::to_owned)
        .collect();
    if ids.iter().any(|id| id == FORBIDDEN_ONE) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": { "code": "forbidden", "message": FORBIDDEN_MESSAGE } })),
        )
            .into_response();
    }
    let targets: Vec<Value> = ids
        .iter()
        .map(|id| {
            if company == Some(COMPANY) {
                target(&kind, id)
            } else {
                target(&kind, MISSING)
            }
        })
        .collect();
    let types: Vec<&str> = match kind.as_str() {
        "title" => vec![
            "nota_fiscal",
            "boleto",
            "cupom",
            "contrato",
            "pedido",
            "outro",
        ],
        "settlement" if ids.iter().any(|id| id == OFFSET) => vec!["outro"],
        "settlement" => vec!["comprovante", "recibo", "outro"],
        _ => vec![],
    };
    let all_ok = targets.iter().all(|target| target["state"] == "ok");
    let suggested = query_value(query, "type").filter(|kept| types.contains(&kept.as_str()));
    let alvo = match kind.as_str() {
        "title" => "conta",
        "settlement" => "baixa",
        _ => "contrato",
    };
    let url = all_ok.then(|| {
        let mut url = format!(
            "https://app.example.com/anexar?empresa={COMPANY}&alvo={alvo}&ids={}",
            ids.join(",")
        );
        if let Some(kept) = &suggested {
            url.push_str(&format!("&tipo={kept}"));
        }
        url
    });
    Json(json!({ "data": {
        "target": kind, "types": types, "attach_url": url, "targets": targets,
    } }))
    .into_response()
}

fn document(id: &str) -> Value {
    json!({ "data": {
        "id": id, "type": "comprovante",
        "file_name": "comprovante-rk-2026-10-03.pdf", "original_name": "pix-rk-0310.pdf",
        "fields": { "paid_on": "2026-10-03", "amount": 5_000_000, "bank": "X" },
        "current_version": { "uploaded_at": "2026-10-04T12:00:00Z" },
        "links": [
            { "target": "settlement", "title_id": TITLE, "settlement_id": LINKED, "label": "Venda soja RK" },
        ],
    } })
}

fn attach_api(seen: Seen) -> impl FnOnce(String) -> Router {
    move |resource| {
        let targets = Arc::clone(&seen);
        let documents = Arc::clone(&seen);
        let confirmations = Arc::clone(&seen);
        fake_api(resource)
            .route(
                "/attach-targets",
                get(move |headers: HeaderMap, RawQuery(query): RawQuery| {
                    let tape = Arc::clone(&targets);
                    async move {
                        let query = query.unwrap_or_default();
                        let company = headers
                            .get("x-company-id")
                            .and_then(|value| value.to_str().ok())
                            .map(str::to_owned);
                        tape.lock().unwrap().push((
                            "/attach-targets".to_owned(),
                            query.clone(),
                            company.clone(),
                        ));
                        attach_targets(&query, company.as_deref())
                    }
                }),
            )
            .route(
                "/documents/{id}",
                get(move |Path(id): Path<String>| {
                    let tape = Arc::clone(&documents);
                    async move {
                        tape.lock()
                            .unwrap()
                            .push((format!("/documents/{id}"), String::new(), None));
                        if id == HIDDEN_DOCUMENT {
                            return (
                                StatusCode::NOT_FOUND,
                                Json(json!({ "error": { "code": "not_found", "message": "Registro não encontrado." } })),
                            )
                                .into_response();
                        }
                        Json(document(&id)).into_response()
                    }
                }),
            )
            .route(
                "/assistant/confirmations",
                post(move || {
                    let tape = Arc::clone(&confirmations);
                    async move {
                        tape.lock().unwrap().push((
                            "/assistant/confirmations".to_owned(),
                            String::new(),
                            None,
                        ));
                        StatusCode::INTERNAL_SERVER_ERROR
                    }
                }),
            )
    }
}

async fn attach_server() -> (super::Server, Seen) {
    let seen = Seen::default();
    let server = server_with(attach_api(Arc::clone(&seen))).await;
    (server, seen)
}

fn link(target: &str, ids: &[&str]) -> Value {
    json!({ "company_id": COMPANY, "target": target, "ids": ids })
}

async fn tool_names(server: &super::Server, token: &str) -> Vec<String> {
    let response = server.rpc(Some(token), "tools/list", json!({})).await;
    let body: Value = response.json().await.unwrap();
    body["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect()
}

fn calls(seen: &Seen, path: &str) -> usize {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|(seen, _, _)| seen == path)
        .count()
}

#[tokio::test]
async fn the_tool_is_offered_only_with_a_full_company() {
    let (server, _) = attach_server().await;
    assert!(
        !tool_names(&server, TOKEN)
            .await
            .iter()
            .any(|name| name == crate::attach::TOOL)
    );
    assert!(
        !tool_names(&server, WRITER)
            .await
            .iter()
            .any(|name| name == crate::attach::TOOL)
    );
    assert!(
        tool_names(&server, FULL)
            .await
            .iter()
            .any(|name| name == crate::attach::TOOL)
    );
    assert!(
        tool_names(&server, MULTI)
            .await
            .iter()
            .any(|name| name == crate::attach::TOOL)
    );
    let response = server.rpc(Some(FULL), "tools/list", json!({})).await;
    let body: Value = response.json().await.unwrap();
    let tool = body["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == crate::attach::TOOL)
        .cloned()
        .unwrap();
    assert_eq!(tool["title"], "Criar link para anexar documento");
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
    let response = server
        .rpc(
            Some(TOKEN),
            "tools/call",
            json!({ "name": crate::attach::TOOL, "arguments": link("settlement", &[OK_1]) }),
        )
        .await;
    let body: Value = response.json().await.unwrap();
    assert!(
        body["error"].is_object(),
        "a read-only connection has no such tool"
    );
}

#[tokio::test]
async fn a_link_for_one_settlement_follows_15_2_and_registers_nothing() {
    let (server, seen) = attach_server().await;
    let mut arguments = link("settlement", &[OK_1, OK_1]);
    arguments["suggested_type"] = json!("comprovante");
    let (error, text) = server.call_as(FULL, crate::attach::TOOL, arguments).await;
    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    let url = format!(
        "https://app.example.com/anexar?empresa={COMPANY}&alvo=baixa&ids={OK_1}&tipo=comprovante"
    );
    assert_eq!(answer["url"], url.as_str());
    assert_eq!(answer["company"]["id"], COMPANY);
    assert_eq!(answer["suggested_type"], "comprovante");
    assert_eq!(answer["targets"].as_array().unwrap().len(), 1);
    assert_eq!(
        answer["message"],
        format!(
            "Abra o link, escolha o arquivo e toque em Anexar. O arquivo não passa pelo chat.\n{url}\n\
Empresa: Fazenda Boa\nOnde fica: Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK\n\
Tipo sugerido: Comprovante de pagamento"
        )
    );
    let seen = seen.lock().unwrap();
    let asked: Vec<_> = seen
        .iter()
        .filter(|(path, _, _)| path == "/attach-targets")
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].2.as_deref(), Some(COMPANY));
    assert_eq!(query_value(&asked[0].1, "ids").as_deref(), Some(OK_1));
    assert!(
        !seen
            .iter()
            .any(|(path, _, _)| path == "/assistant/confirmations")
    );
}

#[tokio::test]
async fn several_targets_are_listed_and_a_dropped_suggestion_is_silent() {
    let (server, _) = attach_server().await;
    let mut arguments = link("settlement", &[OK_1, OFFSET]);
    arguments["suggested_type"] = json!("comprovante");
    let (error, text) = server.call_as(FULL, crate::attach::TOOL, arguments).await;
    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer["suggested_type"], Value::Null);
    let message = answer["message"].as_str().unwrap();
    assert!(
        message.contains("Onde fica: 2 baixas\nBaixa de"),
        "{message}"
    );
    assert!(
        message.ends_with("Cada arquivo fica ligado às 2 baixas."),
        "{message}"
    );
    assert!(!message.contains("Tipo sugerido"));
}

#[tokio::test]
async fn the_contract_link_has_its_own_opening_and_no_type() {
    let (server, _) = attach_server().await;
    let (error, text) = server
        .call_as(FULL, crate::attach::TOOL, link("contract", &[CONTRACT]))
        .await;
    assert!(!error, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    let message = answer["message"].as_str().unwrap();
    assert!(message.starts_with("Abra o link, escolha o PDF ou a foto do contrato assinado"));
    assert!(message.ends_with("Onde fica: Contrato de venda 004/2026 · Agro Comércio"));
}

#[tokio::test]
async fn refusals_give_no_link() {
    let (server, _) = attach_server().await;
    let cases = [
        (link("settlement", &[OK_1, MISSING]), NOT_FOUND),
        (link("title", &[PAYROLL]), NOT_FOUND),
        (link("settlement", &[OF_EMPLOYEE]), NOT_FOUND),
        (link("contract", &[CONTRACT_BUYER]), NOT_FOUND),
        (link("settlement", &[OK_1, REVERSED]), REVERSED_MESSAGE),
        (link("title", &[FULL_ONE]), FULL_MESSAGE),
        (link("settlement", &[FORBIDDEN_ONE]), FORBIDDEN_MESSAGE),
        (link("settlement", &[OK_1, NO_PARTNERS]), UNEXPECTED),
        (link("title", &[NULL_PARTNERS]), UNEXPECTED),
    ];
    for (arguments, expected) in cases {
        let (error, text) = server.call_as(FULL, crate::attach::TOOL, arguments).await;
        assert!(error, "{text}");
        assert_eq!(text, expected);
        assert!(!text.contains("https://"));
    }
}

#[tokio::test]
async fn a_bad_shape_calls_nothing() {
    let (server, seen) = attach_server().await;
    for arguments in [
        json!({ "company_id": COMPANY, "target": "conta", "ids": [OK_1] }),
        json!({ "company_id": COMPANY, "target": "contract", "ids": [CONTRACT, OK_1] }),
        json!({ "company_id": COMPANY, "target": "contract", "ids": [CONTRACT], "suggested_type": "contrato" }),
        json!({ "company_id": COMPANY, "target": "title", "ids": ["1"] }),
    ] {
        let (error, _) = server.call_as(FULL, crate::attach::TOOL, arguments).await;
        assert!(error);
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_company_pick_refuses_a_read_company_and_a_foreign_one_before_any_call() {
    let (server, seen) = attach_server().await;
    let mut arguments = link("settlement", &[OK_1]);
    arguments["company_id"] = json!(COMPANY_B);
    let (error, text) = server.call_as(MULTI, crate::attach::TOOL, arguments).await;
    assert!(error);
    assert_eq!(
        text,
        "Esta empresa está conectada só para consulta. O assistente não grava nela."
    );
    let mut arguments = link("settlement", &[OK_1]);
    arguments["company_id"] = json!(uuid::Uuid::now_v7().to_string());
    let (error, text) = server.call_as(MULTI, crate::attach::TOOL, arguments).await;
    assert!(error);
    assert_eq!(
        text,
        "Esta empresa não está nesta conexão. Use list_companies."
    );
    let arguments = json!({ "target": "settlement", "ids": [OK_1] });
    let (error, text) = server.call_as(MULTI, crate::attach::TOOL, arguments).await;
    assert!(error);
    assert!(text.starts_with("Pergunte ao membro em qual empresa."));
    assert_eq!(calls(&seen, "/attach-targets"), 0);
    let (error, text) = server
        .call_as(MULTI, crate::attach::TOOL, link("settlement", &[OK_1]))
        .await;
    assert!(!error, "{text}");
}

#[tokio::test]
async fn the_link_counts_in_the_company_budget() {
    let (server, seen) = attach_server().await;
    for _ in 0..crate::limits::CALLS_PER_MINUTE {
        let (error, text) = server
            .call_as(FULL, crate::attach::TOOL, link("settlement", &[OK_1]))
            .await;
        assert!(!error, "{text}");
    }
    let before = calls(&seen, "/attach-targets");
    let (error, text) = server
        .call_as(FULL, crate::attach::TOOL, link("settlement", &[OK_1]))
        .await;
    assert!(error);
    assert_eq!(text, crate::api::TOO_MANY);
    assert_eq!(calls(&seen, "/attach-targets"), before);
}

#[tokio::test]
async fn the_link_fails_closed_when_the_employees_cannot_be_read() {
    let seen = Seen::default();
    let tape = Arc::clone(&seen);
    let server = server_with(move |resource| {
        super::fake_api_with(
            resource,
            get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
        )
        .route(
            "/attach-targets",
            get(move || {
                let tape = Arc::clone(&tape);
                async move {
                    tape.lock()
                        .unwrap()
                        .push(("/attach-targets".to_owned(), String::new(), None));
                    StatusCode::IM_A_TEAPOT
                }
            }),
        )
    })
    .await;
    let (error, _) = server
        .call_as(FULL, crate::attach::TOOL, link("settlement", &[OK_1]))
        .await;
    assert!(error);
    assert_eq!(calls(&seen, "/attach-targets"), 0);
}

// The preview of `finance_document_link` (Decision 6). The operation reaches
// `preview_write` once `openapi.json` is regenerated; until then the enricher is
// called directly, as `preview_write` calls it.

async fn assistant() -> (Assistant, Seen) {
    let seen = Seen::default();
    let api = attach_api(Arc::clone(&seen))("http://127.0.0.1/mcp".to_owned());
    (assistant_over(api).await, seen)
}

pub(super) async fn assistant_over(api: Router) -> Assistant {
    let api = listen(api).await;
    let config = Config::from_lookup(|name| {
        Some(match name {
            "BIND_ADDRESS" => "127.0.0.1:0".to_owned(),
            "MCP_PUBLIC_URL" => "http://127.0.0.1/mcp".to_owned(),
            "API_INTERNAL_URL" => format!("http://{api}"),
            "API_PUBLIC_URL" => "https://api.example.com".to_owned(),
            "MCP_INTROSPECTION_SECRET" => SECRET.to_owned(),
            _ => return None,
        })
    })
    .unwrap();
    let state = crate::state(&config).unwrap();
    Assistant {
        state: Arc::new(state),
    }
}

fn identity() -> Identity {
    Identity {
        token: FULL.to_owned(),
        user_id: USER.parse().unwrap(),
        company_id: COMPANY.parse().unwrap(),
        connection_id: CONNECTION.parse().unwrap(),
        scope: "full".to_owned(),
        companies: Arc::new(vec![CompanyScope {
            company_id: COMPANY.parse().unwrap(),
            scope: "full".to_owned(),
        }]),
    }
}

pub(super) async fn enrich(
    assistant: &Assistant,
    document: &str,
    links: Value,
) -> crate::enrichers::Enriched {
    let path = Map::from_iter([("id".to_owned(), json!(document))]);
    assistant
        .document_link(&identity(), &path, &json!({ "links": links }))
        .await
        .unwrap()
}

fn settlement(id: &str) -> Value {
    json!({ "target": "settlement", "id": id })
}

#[tokio::test]
async fn the_link_preview_lists_the_document_each_target_and_the_count() {
    let (assistant, seen) = assistant().await;
    let enriched = enrich(
        &assistant,
        DOCUMENT,
        json!([
            settlement(LINKED),
            settlement(OK_1),
            settlement(OK_2),
            settlement(OK_1)
        ]),
    )
    .await;
    assert!(enriched.blocked.is_none(), "{enriched:?}");
    let target = "Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK";
    assert_eq!(
        enriched.lines,
        vec![
            "Documento: Comprovante de pagamento · comprovante-rk-2026-10-03.pdf · pix-rk-0310.pdf · 03/10/2026 · R$ 50.000,00".to_owned(),
            format!("{target} (já ligado; fica como está)"),
            target.to_owned(),
            target.to_owned(),
            "O mesmo arquivo fica ligado a 3 baixas (2 novas); nada é copiado.".to_owned(),
        ]
    );
    assert_eq!(
        enriched.body,
        Some(json!({ "links": [settlement(OK_1), settlement(OK_2)] }))
    );
    assert_eq!(calls(&seen, "/attach-targets"), 1);
    assert_eq!(calls(&seen, &format!("/documents/{DOCUMENT}")), 1);
    assert_eq!(calls(&seen, "/assistant/confirmations"), 0);
}

#[tokio::test]
async fn the_link_preview_reads_targets_once_per_kind() {
    let (assistant, seen) = assistant().await;
    let enriched = enrich(
        &assistant,
        DOCUMENT,
        json!([settlement(OK_1), { "target": "title", "id": TITLE }, settlement(OK_2)]),
    )
    .await;
    assert_eq!(calls(&seen, "/attach-targets"), 2);
    let check = enriched.blocked.unwrap();
    assert_eq!(check["code"], "type_mismatch");
    assert_eq!(
        check["message"],
        "Um comprovante de pagamento só pode ficar em baixas."
    );
}

#[tokio::test]
async fn the_link_preview_blocks_per_decision_6() {
    let (assistant, _) = assistant().await;
    let cases = [
        (
            HIDDEN_DOCUMENT,
            json!([settlement(OK_1)]),
            "not_found",
            "Não encontrei esse documento nesta empresa.",
        ),
        (
            DOCUMENT,
            json!([settlement(OK_1), settlement(MISSING)]),
            "not_found",
            NOT_FOUND,
        ),
        (
            DOCUMENT,
            json!([settlement(OF_EMPLOYEE)]),
            "not_found",
            NOT_FOUND,
        ),
        (
            DOCUMENT,
            json!([settlement(REVERSED)]),
            "settlement_reversed",
            REVERSED_MESSAGE,
        ),
        (
            DOCUMENT,
            json!([settlement(FULL_ONE)]),
            "attachment_limit",
            FULL_MESSAGE,
        ),
        (
            DOCUMENT,
            json!([settlement(OFFSET)]),
            "offset_has_no_payment",
            "Compensação na troca não tem pagamento; o comprovante é o próprio contrato ou a nota.",
        ),
        (
            DOCUMENT,
            json!([settlement(LINKED)]),
            "already_linked",
            "O documento já está em todas essas baixas.",
        ),
        (
            DOCUMENT,
            json!([settlement(FORBIDDEN_ONE)]),
            "forbidden",
            FORBIDDEN_MESSAGE,
        ),
    ];
    for (document, links, code, message) in cases {
        let enriched = enrich(&assistant, document, links).await;
        let check = enriched
            .blocked
            .unwrap_or_else(|| panic!("{code} not blocked"));
        assert_eq!(check["code"], code);
        assert_eq!(check["message"], message);
        assert_eq!(enriched.lines, vec![message.to_owned()]);
    }
}

#[tokio::test]
async fn the_link_preview_refuses_a_malformed_body() {
    let (assistant, seen) = assistant().await;
    let path = Map::from_iter([("id".to_owned(), json!(DOCUMENT))]);
    for body in [
        json!({ "links": [] }),
        json!({ "links": [{ "target": "contract", "id": OK_1 }] }),
        json!({ "links": [{ "target": "settlement", "id": "x" }] }),
        json!({}),
    ] {
        assert!(
            assistant
                .document_link(&identity(), &path, &body)
                .await
                .is_err()
        );
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn the_apply_of_a_link_says_what_was_linked_or_that_it_will_check() {
    let path = format!("/documents/{DOCUMENT}/links");
    let item = crate::writes::tests_support::unconfirmed(0, None, &path, &json!({}));
    assert_eq!(item["message"], crate::attach::LINK_UNCONFIRMED);
    assert_eq!(item["check"]["operation_id"], "finance_document_get");
    assert_eq!(item["check"]["path"]["id"], DOCUMENT);
}

#[tokio::test]
async fn the_link_preview_fails_closed_on_a_target_without_partner_ids() {
    let (assistant, _) = assistant().await;
    let path = Map::from_iter([("id".to_owned(), json!(DOCUMENT))]);
    for id in [NO_PARTNERS, NULL_PARTNERS] {
        let failure = assistant
            .document_link(&identity(), &path, &json!({ "links": [settlement(id)] }))
            .await
            .unwrap_err();
        assert_eq!(failure.message, UNEXPECTED);
    }
    let failure = assistant
        .document_link(
            &identity(),
            &path,
            &json!({ "links": [settlement(LINKED), settlement(NO_PARTNERS)] }),
        )
        .await
        .unwrap_err();
    assert_eq!(failure.message, UNEXPECTED);
}
