//! ADR 0035 slice 1, build 1-I, QA: the authorization matrix, the assistant and key refusals,
//! the limits and the render permits under the real router, and company isolation in the
//! adapters, the export and the purge.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use shared_kernel::PageRequest;
use shared_kernel::export::ExportContent;

use super::qa_78_s1a::{Person, add_member, company, member_id, person};
use super::*;
use crate::adapters::{
    FinanceContractPicker, FinanceContractPrintSource, PrintableFormsCompanyData,
};

const AC_71: &str =
    include_str!("../../../../crates/printable_forms/tests/golden/documents/ac_71_definition.json");

fn ac_71() -> Value {
    serde_json::from_str(AC_71).unwrap()
}

struct Desk<'a> {
    api: &'a Running,
    token: String,
    company: String,
}

impl Desk<'_> {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, body) = self
            .api
            .call(method, path, Some(&self.token), Some(&self.company), body)
            .await;
        (status, body)
    }

    async fn created(&self, path: &str, body: Value) -> String {
        let (status, created) = self.call("POST", path, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{path} {created}");
        created["data"]["id"].as_str().unwrap().to_string()
    }

    fn company_id(&self) -> Uuid {
        self.company.parse().unwrap()
    }

    async fn fiscal_profile(&self) {
        sqlx::query(
            "INSERT INTO fiscal.profiles
               (company_id, legal_name, trade_name, state_registration, tax_regime, street,
                number, complement, district, city, city_code, state, zip, environment, series,
                next_number, updated_at)
             VALUES ($1, 'Cerealista Rio Verde Ltda.', 'Rio Verde Grãos', '109876543', 'normal',
                     'Avenida Presidente Vargas', '1500', NULL, 'Centro', 'Rio Verde', '5218805',
                     'GO', '75901000', 'homologation', 1, 1, now())",
        )
        .bind(self.company_id())
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    async fn partner(&self, name: &str, document: &str, types: Value) -> String {
        self.created(
            "/partners",
            json!({
                "name": name,
                "phone": "(64) 99999-1234",
                "document": document,
                "state_registration": "987654321",
                "types": types
            }),
        )
        .await
    }

    async fn contract(&self, kind: &str, number: &str, partner: &str, extra: Value) -> String {
        let (status, products) = self.call("GET", "/products", None).await;
        assert_eq!(status, StatusCode::OK);
        let soy = match products["data"].as_array().and_then(|list| list.first()) {
            Some(product) => product["id"].as_str().unwrap().to_string(),
            None => {
                self.created(
                    "/products",
                    json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }),
                )
                .await
            }
        };
        let (_, harvests) = self.call("GET", "/harvests", None).await;
        let harvest = match harvests["data"].as_array().and_then(|list| list.first()) {
            Some(harvest) => harvest["id"].as_str().unwrap().to_string(),
            None => {
                self.created(
                    "/harvests",
                    json!({ "name": "2026/27", "crop": "soybean", "starts_on": "2026-09-01", "ends_on": "2027-08-31" }),
                )
                .await
            }
        };
        let mut body = json!({
            "kind": kind, "number": number, "partner_id": partner, "product_id": soy,
            "harvest_id": harvest, "quantity": 60_000_000,
            "delivery_from": "2027-02-01", "delivery_until": "2027-03-31",
            "pricing": "fixed", "price_per_sack": 12_000,
            "payment_modality": "term", "payment_term_days": 30,
        });
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            body[key] = value;
        }
        self.created("/contracts", body).await
    }

    async fn published_template(&self) -> String {
        let template = self
            .created(
                "/printable-forms/templates",
                json!({ "name": "Contrato de compra de grãos", "kind": "document" }),
            )
            .await;
        let (status, saved) = self
            .call(
                "PUT",
                &format!("/printable-forms/templates/{template}/draft"),
                Some(json!({ "definition": ac_71(), "row_version": 1 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let (status, published) = self
            .call(
                "POST",
                &format!("/printable-forms/templates/{template}/publish"),
                Some(json!({ "row_version": saved["data"]["draft"]["row_version"] })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{published}");
        template
    }

    async fn issue(&self, template: &str, contract: &str) -> (StatusCode, Value) {
        self.call(
            "POST",
            "/printable-forms/issued",
            Some(json!({
                "request_id": Uuid::now_v7(),
                "template_id": template,
                "template_version": 1,
                "record_id": contract,
                "free_values": {}
            })),
        )
        .await
    }

    async fn issue_preview(&self, template: &str, contract: &str) -> (StatusCode, Value) {
        self.call(
            "POST",
            &format!("/printable-forms/templates/{template}/issue-preview"),
            Some(json!({ "template_version": 1, "record_id": contract, "free_values": {} })),
        )
        .await
    }

    async fn preview(&self) -> (StatusCode, Value) {
        self.call(
            "POST",
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": ac_71() })),
        )
        .await
    }
}

async fn owner_desk(api: &Running) -> (Person, Desk<'_>) {
    let owner = person(
        api,
        "Dora",
        "dora@example.com",
        "(14) 95555-5555",
        "390.533.447-05",
    )
    .await;
    let company = company(api, &owner, "Cerealista Boa Safra", "11.222.333/0001-81").await;
    let desk = Desk {
        api,
        token: owner.token.clone(),
        company,
    };
    (owner, desk)
}

async fn second_company<'a>(api: &'a Running, owner: &Person) -> Desk<'a> {
    let company = company(api, owner, "Fazenda Vizinha", "11.444.777/0001-61").await;
    Desk {
        api,
        token: owner.token.clone(),
        company,
    }
}

const MEMBER_DOCUMENTS: [&str; 5] = [
    "111.444.777-35",
    "168.995.350-09",
    "746.971.314-01",
    "935.411.347-80",
    "453.178.287-91",
];

async fn restricted<'a>(
    desk: &Desk<'a>,
    owner: &Person,
    index: usize,
    email: &str,
    permissions: &[&str],
) -> Desk<'a> {
    let member = person(
        desk.api,
        "Ana",
        email,
        &format!("(14) 9999{index}-999{index}"),
        MEMBER_DOCUMENTS[index],
    )
    .await;
    let (status, body) = add_member(
        desk.api,
        owner,
        &desk.company,
        email,
        "restricted",
        permissions,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    Desk {
        api: desk.api,
        token: member.token,
        company: desk.company.clone(),
    }
}

async fn stored_pdf(api: &Running, key: &str) -> Vec<u8> {
    use futures_util::TryStreamExt;
    let stored = api.file_storage.get(key).await.unwrap().unwrap();
    let chunks: Vec<bytes::Bytes> = stored.body.try_collect().await.unwrap();
    chunks.concat()
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn seeded<'a>(api: &'a Running) -> (Person, Desk<'a>, String, String, String) {
    let (owner, desk) = owner_desk(api).await;
    desk.fiscal_profile().await;
    let joao = desk
        .partner("João da Silva", "529.982.247-25", json!(["producer"]))
        .await;
    let contract = desk
        .contract("purchase", "004/2026", &joao, json!({}))
        .await;
    let template = desk.published_template().await;
    let (status, issued) = desk.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let issued_id = issued["data"]["id"].as_str().unwrap().to_string();
    (owner, desk, template, contract, issued_id)
}

#[sqlx::test]
async fn a_reader_an_issuer_without_record_permissions_and_a_stranger_reach_only_their_routes(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (owner, desk, template, contract, issued_id) = seeded(&api).await;
    let reader = restricted(
        &desk,
        &owner,
        0,
        "leitor@example.com",
        &["printable_form:read"],
    )
    .await;
    let only_issue = restricted(
        &desk,
        &owner,
        1,
        "emissor@example.com",
        &["printable_form:issue"],
    )
    .await;
    let unrelated = restricted(&desk, &owner, 2, "outro@example.com", &["partner:read"]).await;

    for (who, name) in [(&reader, "reader"), (&only_issue, "issuer")] {
        let (status, body) = who.call("GET", "/printable-forms/limits", None).await;
        assert_eq!(status, StatusCode::OK, "{name} limits {body}");
        let (status, body) = who
            .call("GET", "/printable-forms/document-catalog", None)
            .await;
        assert_eq!(status, StatusCode::OK, "{name} catalog {body}");
    }
    for path in [
        "/printable-forms/limits",
        "/printable-forms/document-catalog",
    ] {
        let (status, _) = unrelated.call("GET", path, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: M, I or R only");
    }

    let (status, body) = reader.call("GET", "/printable-forms/issued", None).await;
    assert_eq!(status, StatusCode::OK, "reader list {body}");
    let (status, body) = reader
        .call("GET", &format!("/printable-forms/issued/{issued_id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "reader get {body}");
    let (status, body) = reader.call("GET", "/printable-forms/templates", None).await;
    assert_eq!(status, StatusCode::OK, "reader templates {body}");
    let (status, body) = reader
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "reader template {body}");
    let (status, body) = reader.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "reader issue {body}");
    let (status, _) = reader
        .call(
            "POST",
            "/printable-forms/templates",
            Some(json!({ "name": "Novo", "kind": "document" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = reader.preview().await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the builder preview is manage only"
    );
    let (status, _) = reader
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, listed) = only_issue
        .call("GET", "/printable-forms/issued", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(
        listed["meta"]["total"], 0,
        "an issuer without read lists only what they issued"
    );
    for path in [
        format!("/printable-forms/issued/{issued_id}"),
        format!("/printable-forms/issued/{issued_id}/pdf"),
    ] {
        let (status, _) = only_issue.call("GET", &path, None).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "the owner's document: {path}"
        );
    }
    let (status, _) = only_issue
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "I reads the template");
    let (status, _) = only_issue
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the picker needs contract:read"
    );
    let (status, _) = only_issue.issue_preview(&template, &contract).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a contract source needs contract:read"
    );
    let (status, _) = only_issue.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = unrelated.call("GET", "/printable-forms/issued", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = unrelated
        .call("GET", "/printable-forms/templates", None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = unrelated.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(count(&api.pool, "printable_forms.issued_forms").await, 1);
}

#[sqlx::test]
async fn an_issuer_needs_contract_read_and_partner_read_when_the_version_prints_the_partner(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (owner, desk, template, contract, _) = seeded(&api).await;
    let issue_contract = restricted(
        &desk,
        &owner,
        2,
        "contrato@example.com",
        &["printable_form:issue", "contract:read"],
    )
    .await;
    let issue_all = restricted(
        &desk,
        &owner,
        3,
        "completo@example.com",
        &["printable_form:issue", "contract:read", "partner:read"],
    )
    .await;

    let (status, _) = issue_contract
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the picker applies the record permissions of the version too"
    );
    let (status, _) = issue_all
        .call(
            "GET",
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = issue_contract.issue_preview(&template, &contract).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the version prints partner keys beyond the name: partner:read too {body}"
    );
    let (status, _) = issue_contract.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body) = issue_all.issue_preview(&template, &contract).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = issue_all.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let own_id = body["data"]["id"].as_str().unwrap().to_string();
    let (status, listed) = issue_all.call("GET", "/printable-forms/issued", None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["meta"]["total"], 1, "only the document they issued");
    assert_eq!(listed["data"][0]["id"], own_id.as_str());
    for path in [
        format!("/printable-forms/issued/{own_id}"),
        format!("/printable-forms/issued/{own_id}/pdf"),
    ] {
        let (status, _) = issue_all.call("GET", &path, None).await;
        assert_eq!(status, StatusCode::OK, "their own document: {path}");
    }
    assert_eq!(count(&api.pool, "printable_forms.issued_forms").await, 2);
}

#[sqlx::test]
async fn a_member_with_manage_builds_and_publishes_but_cannot_issue_or_read_issued_documents(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (owner, desk) = owner_desk(&api).await;
    let manager = restricted(
        &desk,
        &owner,
        0,
        "gestor@example.com",
        &["printable_form_template:manage"],
    )
    .await;

    let template = manager.published_template().await;
    let (preview, body) = manager.preview().await;
    let (issued, _) = manager.call("GET", "/printable-forms/issued", None).await;
    let (templates, _) = manager
        .call("GET", "/printable-forms/templates", None)
        .await;
    let (issue, _) = manager.issue(&template, &Uuid::now_v7().to_string()).await;

    assert_eq!(preview, StatusCode::OK, "{body}");
    assert_eq!(issued, StatusCode::FORBIDDEN);
    assert_eq!(templates, StatusCode::OK);
    assert_eq!(issue, StatusCode::FORBIDDEN);
}

const TEXTS: &str = "/printable-forms/assistant/template-texts";

fn concrete(path: &str) -> String {
    let id = Uuid::now_v7().to_string();
    let concrete = path.replace("{number}", "1").replace("{id}", &id);
    if path == TEXTS {
        format!("{concrete}?ids={id}")
    } else {
        concrete
    }
}

fn spec_operations() -> Vec<(String, String)> {
    let spec = serde_json::to_value(openapi::spec()).unwrap();
    let mut operations = Vec::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        if !path.starts_with("/printable-forms/") {
            continue;
        }
        for method in item.as_object().unwrap().keys() {
            operations.push((method.to_uppercase(), concrete(path)));
        }
    }
    operations
}

fn writable_body(method: &str, path: &str) -> Value {
    let id = Uuid::now_v7();
    if path.ends_with("/printable-forms/templates") && method == "POST" {
        json!({ "name": "Modelo do assistente", "kind": "document" })
    } else if path.ends_with("/printable-forms/issued") {
        json!({
            "request_id": id, "template_id": id, "template_version": 1,
            "record_id": id, "free_values": {}
        })
    } else if path.ends_with("/document-preview") || path.ends_with("/convert-definition") {
        json!({ "definition": ac_71() })
    } else if path.ends_with("/draft") && method == "PUT" {
        json!({ "definition": ac_71(), "row_version": 1 })
    } else if path.ends_with("/draft") && method == "PATCH" {
        json!({
            "draft": { "number": 1, "row_version": 1, "definition_sha256": "0".repeat(64) },
            "changes": [{ "op": "convert_to_designed" }]
        })
    } else if path.ends_with("/edit-preview") {
        json!({ "changes": [{ "op": "convert_to_designed" }] })
    } else if path.ends_with("/publish") {
        json!({ "row_version": 1 })
    } else if path.ends_with("/issue-preview") {
        json!({ "template_version": 1, "record_id": id, "free_values": {} })
    } else if method == "PATCH" {
        json!({ "name": "Outro nome" })
    } else {
        json!({})
    }
}

#[sqlx::test]
async fn the_full_assistant_reaches_only_what_a_draft_needs(pool: PgPool) {
    let Connected { api, access, .. } = connect_assistant_with(pool, "full").await;
    let spec = serde_json::to_value(openapi::spec()).unwrap();
    let lines = crate::assistant_operations::parse(crate::assistant_operations::FILE).unwrap();

    let mut closed = 0;
    let mut refused = BTreeSet::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        if !path.starts_with("/printable-forms/") {
            continue;
        }
        for (method, operation) in item.as_object().unwrap() {
            let id = operation["operationId"].as_str().unwrap();
            let status =
                assistant_status(&api, &access, &method.to_uppercase(), &concrete(path)).await;
            if lines[id].class == crate::assistant_operations::Class::Closed {
                assert_eq!(status, StatusCode::FORBIDDEN, "{id}");
                closed += 1;
            } else if status == StatusCode::FORBIDDEN {
                refused.insert(id.to_string());
            }
        }
    }

    assert_eq!(closed, 19);
    let without_a_confirmation_or_the_design = [
        "printable_forms_template_create",
        "printable_forms_template_draft_edit",
        "printable_forms_template_draft_edit_preview",
    ];
    assert_eq!(
        refused,
        BTreeSet::from(without_a_confirmation_or_the_design.map(String::from))
    );
    assert_eq!(count(&api.pool, "printable_forms.templates").await, 0);
}

async fn assistant_status(api: &Running, access: &str, method: &str, path: &str) -> StatusCode {
    if method == "GET" {
        mcp_get(&api.router, path, access, Some(MCP_SECRET)).await.0
    } else {
        let body = writable_body(method, path);
        mcp_send(&api.router, method, path, access, None, &body)
            .await
            .0
    }
}

async fn refused_everywhere(pool: PgPool, scope: &str) {
    let Connected { api, access, .. } = connect_assistant_with(pool, scope).await;
    let operations = spec_operations();
    assert_eq!(operations.len(), 31);
    for (method, path) in operations {
        assert_eq!(
            assistant_status(&api, &access, &method, &path).await,
            StatusCode::FORBIDDEN,
            "{scope} {method} {path}"
        );
    }
    assert_eq!(count(&api.pool, "printable_forms.templates").await, 0);
}

#[sqlx::test]
async fn the_reading_connection_is_refused_on_every_printable_forms_route(pool: PgPool) {
    refused_everywhere(pool, "read").await;
}

#[sqlx::test]
async fn the_partners_and_titles_connection_is_refused_on_every_printable_forms_route(
    pool: PgPool,
) {
    refused_everywhere(pool, "partners_titles").await;
}

#[sqlx::test]
async fn the_texts_of_the_templates_do_not_exist_for_a_person_or_with_the_assistant_off(
    pool: PgPool,
) {
    let path = format!("{TEXTS}?ids={}", Uuid::now_v7());
    let Connected {
        api,
        access,
        session,
        company,
    } = connect_assistant_with(pool.clone(), "full").await;
    let (status, _, _) = api
        .call("GET", &path, Some(&session), Some(&company), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = mcp_get(&api.router, &path, &access, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let off = Running::start(pool).await;
    let (status, _, _) = off
        .call("GET", &path, Some(&session), Some(&company), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn the_assistant_never_gets_a_printable_forms_permission_in_a_limited_scope() {
    for permission in printable_forms::PERMISSIONS {
        assert!(
            auth::ASSISTANT_NEVER_GRANTED
                .iter()
                .any(|prefix| permission.starts_with(prefix)),
            "{permission}"
        );
    }
}

#[sqlx::test]
async fn an_integration_key_is_refused_on_the_printable_forms_writes_too_and_cannot_be_updated_into_one(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (_, desk) = owner_desk(&api).await;
    let (status, created) = desk
        .call(
            "POST",
            "/integration-keys",
            Some(json!({ "name": "Leitor", "permissions": ["partner:read", "contract:read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let key = format!("Bearer {}", created["key"].as_str().unwrap());
    let key_id = created["data"]["id"]
        .as_str()
        .or_else(|| created["id"].as_str())
        .unwrap()
        .to_string();

    let mut mismatches = Vec::new();
    for (method, path) in spec_operations()
        .iter()
        .filter(|(method, _)| method != "GET")
    {
        let (status, _, answer) = api
            .call(
                method,
                path,
                Some(&key),
                Some(&desk.company),
                Some(writable_body(method, path)),
            )
            .await;
        if status != StatusCode::FORBIDDEN {
            mismatches.push(format!("{method} {path}: {status} {answer}"));
        }
    }
    let (update, refused) = desk
        .call(
            "PATCH",
            &format!("/integration-keys/{key_id}"),
            Some(json!({ "permissions": ["partner:read", "printable_form:read"] })),
        )
        .await;

    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    assert_eq!(update, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    assert_eq!(
        refused["error"]["message"],
        "Chaves de integração não acessam modelos nem documentos para impressão."
    );
    assert_eq!(count(&api.pool, "printable_forms.templates").await, 0);
}

#[sqlx::test]
async fn the_draft_publish_and_issue_preview_bodies_have_their_own_limits_through_the_app(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (_, desk) = owner_desk(&api).await;
    let id = Uuid::now_v7();
    let padded = |total: usize| json!({ "p": "x".repeat(total - 8) });

    let mut over = Vec::new();
    for (method, path, limit) in [
        (
            "PUT",
            format!("/printable-forms/templates/{id}/draft"),
            512 * 1024,
        ),
        (
            "POST",
            format!("/printable-forms/templates/{id}/publish"),
            512 * 1024,
        ),
        (
            "POST",
            format!("/printable-forms/templates/{id}/issue-preview"),
            256 * 1024,
        ),
    ] {
        let (status, refused) = desk.call(method, &path, Some(padded(limit + 1))).await;
        over.push((path.clone(), status, refused["error"]["code"].clone()));
        let (at_limit, _) = desk.call(method, &path, Some(padded(limit))).await;
        assert_ne!(
            at_limit,
            StatusCode::PAYLOAD_TOO_LARGE,
            "{path} at the limit"
        );
    }

    for (path, status, code) in over {
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{path}");
        assert_eq!(code, "payload_too_large", "{path}");
    }
}

#[sqlx::test]
async fn another_routes_body_keeps_the_default_limit_not_the_printable_forms_one(pool: PgPool) {
    let api = Running::start(pool).await;
    let (_, desk) = owner_desk(&api).await;

    let (status, _) = desk
        .call(
            "POST",
            "/printable-forms/templates",
            Some(json!({ "name": "x".repeat(300 * 1024), "kind": "document" })),
        )
        .await;

    assert_ne!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn the_429_of_the_render_budget_carries_retry_after_600_and_spares_other_routes(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (_, desk) = owner_desk(&api).await;
    let id = Uuid::now_v7();
    for _ in 0..120 {
        desk.call(
            "POST",
            &format!("/printable-forms/templates/{id}/issue-preview"),
            Some(json!({})),
        )
        .await;
    }

    let (status, headers, refused) = api
        .call(
            "POST",
            "/printable-forms/templates/document-preview",
            Some(&desk.token),
            Some(&desk.company),
            Some(json!({})),
        )
        .await;
    let (listing, _) = desk.call("GET", "/printable-forms/templates", None).await;
    let (archive, _) = desk
        .call(
            "POST",
            &format!("/printable-forms/templates/{id}/archive"),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{refused}");
    assert_eq!(headers["retry-after"], "600");
    assert_eq!(listing, StatusCode::OK);
    assert_ne!(archive, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test]
async fn a_render_that_never_started_is_refunded_and_a_malformed_one_is_not(pool: PgPool) {
    let api = Running::start(pool).await;
    let (_, desk) = owner_desk(&api).await;
    let unknown = format!(
        "/printable-forms/templates/{}/issue-preview",
        Uuid::now_v7()
    );
    let valid = json!({ "template_version": 1, "record_id": Uuid::now_v7(), "free_values": {} });

    for round in 0..121 {
        let (status, _) = desk.call("POST", &unknown, Some(valid.clone())).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{round}");
    }
    let (after_not_found, rendered) = desk.preview().await;
    for _ in 0..120 {
        desk.call("POST", &unknown, Some(json!({}))).await;
    }
    let (after_malformed, _) = desk.preview().await;

    assert_eq!(after_not_found, StatusCode::OK, "{rendered}");
    assert_eq!(after_malformed, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test]
async fn a_second_preview_of_the_same_user_is_render_busy_at_once_through_the_app(pool: PgPool) {
    let gateways = gateways();
    let typesetter = gateways.typesetter.clone();
    let api = Running::start_with_gateways(pool, config(Environment::Production), gateways).await;
    let (_, desk) = owner_desk(&api).await;
    let held = typesetter
        .permit(desk.company_id(), Duration::from_secs(1))
        .await
        .unwrap();

    let ((first, first_waited), (second, second_waited)) = tokio::join!(
        async {
            let started = Instant::now();
            let (status, body) = desk.preview().await;
            ((status, body), started.elapsed())
        },
        async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let started = Instant::now();
            let (status, body) = desk
                .call(
                    "POST",
                    &format!("/printable-forms/templates/{}/issue-preview", Uuid::now_v7()),
                    Some(json!({ "template_version": 1, "record_id": Uuid::now_v7(), "free_values": {} })),
                )
                .await;
            ((status, body), started.elapsed())
        }
    );
    drop(held);
    let (after, body) = desk.preview().await;

    assert_eq!(first.0, StatusCode::SERVICE_UNAVAILABLE, "{}", first.1);
    assert!(first_waited >= Duration::from_secs(2), "{first_waited:?}");
    assert_eq!(second.0, StatusCode::SERVICE_UNAVAILABLE, "{}", second.1);
    assert_eq!(second.1["error"]["code"], "render_busy");
    assert!(second_waited < Duration::from_secs(1), "{second_waited:?}");
    assert_eq!(after, StatusCode::OK, "the gate is released: {body}");
}

#[sqlx::test]
async fn a_publish_waits_for_the_company_permit_then_answers_render_busy_and_stays_a_draft(
    pool: PgPool,
) {
    let gateways = gateways();
    let typesetter = gateways.typesetter.clone();
    let api = Running::start_with_gateways(pool, config(Environment::Production), gateways).await;
    let (_, desk) = owner_desk(&api).await;
    let template = desk
        .created(
            "/printable-forms/templates",
            json!({ "name": "Contrato", "kind": "document" }),
        )
        .await;
    let (_, saved) = desk
        .call(
            "PUT",
            &format!("/printable-forms/templates/{template}/draft"),
            Some(json!({ "definition": ac_71(), "row_version": 1 })),
        )
        .await;
    let row_version = saved["data"]["draft"]["row_version"].clone();
    let publish = json!({ "row_version": row_version });
    let path = format!("/printable-forms/templates/{template}/publish");
    let held = typesetter
        .permit(desk.company_id(), Duration::from_secs(1))
        .await
        .unwrap();

    let (busy, refused) = desk.call("POST", &path, Some(publish.clone())).await;
    let published_while_held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM printable_forms.template_versions WHERE status = 'published'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    drop(held);
    let (after, body) = desk.call("POST", &path, Some(publish)).await;

    assert_eq!(busy, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert_eq!(refused["error"]["code"], "render_busy");
    assert_eq!(published_while_held, 0);
    assert_eq!(after, StatusCode::OK, "{body}");
}

#[sqlx::test]
async fn an_issue_refused_as_render_busy_stores_nothing_and_consumes_no_number(pool: PgPool) {
    let gateways = gateways();
    let typesetter = gateways.typesetter.clone();
    let api = Running::start_with_gateways(pool, config(Environment::Production), gateways).await;
    let (_, desk) = owner_desk(&api).await;
    desk.fiscal_profile().await;
    let joao = desk
        .partner("João da Silva", "529.982.247-25", json!(["producer"]))
        .await;
    let contract = desk
        .contract("purchase", "004/2026", &joao, json!({}))
        .await;
    let template = desk.published_template().await;
    let held = typesetter
        .permit(desk.company_id(), Duration::from_secs(1))
        .await
        .unwrap();

    let (busy, refused) = desk.issue(&template, &contract).await;
    let rows = count(&api.pool, "printable_forms.issued_forms").await;
    drop(held);
    let (after, issued) = desk.issue(&template, &contract).await;

    assert_eq!(busy, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert_eq!(refused["error"]["code"], "render_busy");
    assert_eq!(rows, 0);
    assert_eq!(after, StatusCode::CREATED, "{issued}");
    assert_eq!(issued["data"]["number_text"], "Nº 0001");
}

fn page() -> PageRequest {
    PageRequest::new(Some(1), Some(50)).unwrap()
}

#[sqlx::test]
async fn the_contract_picker_adapter_sees_only_the_company_and_kind_it_is_asked_for(pool: PgPool) {
    let api = Running::start(pool).await;
    let (owner, desk) = owner_desk(&api).await;
    let neighbor = second_company(&api, &owner).await;
    let joao = desk
        .partner("João da Silva", "529.982.247-25", json!(["producer"]))
        .await;
    let mine = desk
        .contract("purchase", "004/2026", &joao, json!({}))
        .await;
    let customer = desk
        .partner("Maria Lima", "390.533.447-05", json!(["customer"]))
        .await;
    let sale = desk
        .contract("sale", "S-001/2026", &customer, json!({}))
        .await;
    let silva = neighbor
        .partner("Pedro da Silva", "111.444.777-35", json!(["producer"]))
        .await;
    let theirs = neighbor
        .contract("purchase", "009/2026", &silva, json!({}))
        .await;
    let picker = FinanceContractPicker::new(api.pool.clone());
    use printable_forms::{ContractKind, ContractPicker};

    let by_partner = picker
        .search(
            desk.company_id(),
            ContractKind::Purchase,
            Some("silva"),
            &page(),
        )
        .await
        .unwrap();
    let by_other_number = picker
        .search(
            desk.company_id(),
            ContractKind::Purchase,
            Some("009"),
            &page(),
        )
        .await
        .unwrap();
    let everything = picker
        .search(desk.company_id(), ContractKind::Purchase, None, &page())
        .await
        .unwrap();
    let sales = picker
        .search(desk.company_id(), ContractKind::Sale, None, &page())
        .await
        .unwrap();
    let blank = picker
        .search(
            desk.company_id(),
            ContractKind::Purchase,
            Some("   "),
            &page(),
        )
        .await
        .unwrap();
    let theirs_seen_by_them = picker
        .search(
            neighbor.company_id(),
            ContractKind::Purchase,
            Some("silva"),
            &page(),
        )
        .await
        .unwrap();

    assert_eq!(by_partner.total, 1);
    assert_eq!(by_partner.items[0].id.to_string(), mine);
    assert_eq!(
        by_partner.items[0].partner_name.as_deref(),
        Some("João da Silva")
    );
    assert_eq!(by_partner.items[0].product_name.as_deref(), Some("Soja"));
    assert_eq!(by_partner.items[0].harvest_name.as_deref(), Some("2026/27"));
    assert_eq!(by_other_number.total, 0);
    assert_eq!(everything.total, 1);
    assert_eq!(blank.total, 1);
    assert_eq!(sales.total, 1);
    assert_eq!(sales.items[0].id.to_string(), sale);
    assert_eq!(theirs_seen_by_them.total, 1);
    assert_eq!(theirs_seen_by_them.items[0].id.to_string(), theirs);
}

#[sqlx::test]
async fn the_contract_print_source_adapter_resolves_names_inside_the_company_and_refuses_the_neighbor(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (owner, desk) = owner_desk(&api).await;
    let neighbor = second_company(&api, &owner).await;
    let joao = desk
        .partner("João da Silva", "529.982.247-25", json!(["producer"]))
        .await;
    let broker = desk
        .partner("Carlos Corretor", "390.533.447-05", json!(["broker"]))
        .await;
    let mine = desk
        .contract(
            "purchase",
            "004/2026",
            &joao,
            json!({ "brokerage": { "broker_id": broker, "rate": { "kind": "per_sack", "value": 10 } } }),
        )
        .await;
    let silva = neighbor
        .partner("Pedro da Silva", "111.444.777-35", json!(["producer"]))
        .await;
    let theirs = neighbor
        .contract("purchase", "009/2026", &silva, json!({}))
        .await;
    let source = FinanceContractPrintSource::new(api.pool.clone());
    use printable_forms::ContractPrintSource;

    let own = source
        .find(desk.company_id(), mine.parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    let crossed = source
        .find(desk.company_id(), theirs.parse().unwrap())
        .await
        .unwrap();
    let crossed_back = source
        .find(neighbor.company_id(), mine.parse().unwrap())
        .await
        .unwrap();
    let theirs_own = source
        .find(neighbor.company_id(), theirs.parse().unwrap())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(own.number.as_deref(), Some("004/2026"));
    assert_eq!(own.product_name.as_deref(), Some("Soja"));
    assert_eq!(own.harvest_name.as_deref(), Some("2026/27"));
    assert_eq!(
        own.brokerage.unwrap().broker_name.as_deref(),
        Some("Carlos Corretor")
    );
    assert_eq!(crossed, None);
    assert_eq!(crossed_back, None);
    assert_eq!(theirs_own.number.as_deref(), Some("009/2026"));
    assert!(theirs_own.brokerage.is_none());
}

#[sqlx::test]
async fn the_export_of_a_company_carries_only_its_documents_and_its_pdfs(pool: PgPool) {
    let api = Running::start(pool).await;
    let (owner, desk) = owner_desk(&api).await;
    let neighbor = second_company(&api, &owner).await;
    let mut files = Vec::new();
    for (side, contract_number, document) in [
        (&desk, "004/2026", "529.982.247-25"),
        (&neighbor, "009/2026", "111.444.777-35"),
    ] {
        side.fiscal_profile().await;
        let partner = side
            .partner("João da Silva", document, json!(["producer"]))
            .await;
        let contract = side
            .contract("purchase", contract_number, &partner, json!({}))
            .await;
        let template = side.published_template().await;
        let (status, issued) = side.issue(&template, &contract).await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        let file_id: Uuid = sqlx::query_scalar(
            "SELECT file_id FROM printable_forms.issued_forms WHERE company_id = $1",
        )
        .bind(side.company_id())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        files.push(file_id);
    }
    let source = PrintableFormsCompanyData::new(api.pool.clone());
    use data_export::CompanyDataSource;

    let first = source
        .files(desk.company_id(), data_export::FIRST_PAGE)
        .await
        .unwrap();
    let second = source
        .files(desk.company_id(), data_export::FIRST_PAGE + 1)
        .await
        .unwrap();

    let csv = crate::adapters::testing::text_of(&first, "formularios/emitidos.csv");
    assert!(csv.contains("004/2026"), "{csv}");
    assert!(!csv.contains("009/2026"), "{csv}");
    assert_eq!(csv.lines().count(), 2, "{csv}");
    assert!(first.has_more);
    assert!(!second.has_more);
    assert_eq!(second.entries.len(), 1);
    let pdf = &second.entries[0];
    assert!(
        pdf.path().starts_with("formularios/emitidos/"),
        "{}",
        pdf.path()
    );
    assert!(pdf.path().ends_with("-0001.pdf"), "{}", pdf.path());
    let ExportContent::Stored { key } = pdf.content() else {
        panic!("the PDF is streamed from the file storage");
    };
    assert_eq!(
        key,
        &format!("printable_forms/{}/{}", desk.company, files[0])
    );
    let check = pdf.stored_check().unwrap();
    let stored = stored_pdf(&api, key).await;
    assert_eq!(check.size_bytes as usize, stored.len());
    assert_eq!(
        check.sha256,
        <sha2::Sha256 as sha2::Digest>::digest(&stored)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    let empty = source
        .files(Uuid::now_v7(), data_export::FIRST_PAGE + 1)
        .await
        .unwrap();
    assert!(empty.entries.is_empty());
    assert!(!empty.has_more);
}

#[sqlx::test]
async fn the_export_of_a_removed_company_names_who_issued_and_leaves_a_former_member_blank(
    pool: PgPool,
) {
    use data_export::CompanyDataSource;

    let api = Running::start(pool).await;
    let (owner, desk, template, contract, _) = seeded(&api).await;
    let issuer = restricted(
        &desk,
        &owner,
        1,
        "emissor@example.com",
        &["printable_form:issue", "contract:read", "partner:read"],
    )
    .await;
    let (status, issued) = issuer.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let former = issuer_user(&api).await;
    let member = member_id(&api, &owner, &desk.company, former).await;
    let (status, _) = desk
        .call("DELETE", &format!("/members/{member}"), None)
        .await;
    assert!(status.is_success(), "{status}");
    let (status, _) = desk.call("DELETE", "/company", None).await;
    assert!(status.is_success(), "{status}");

    let batch = PrintableFormsCompanyData::new(api.pool.clone())
        .files(desk.company_id(), data_export::FIRST_PAGE)
        .await
        .unwrap();

    let csv = crate::adapters::testing::text_of(&batch, "formularios/emitidos.csv");
    let issuers: Vec<(&str, &str)> = csv
        .lines()
        .skip(1)
        .map(|line| {
            let mut fields = line.split(';').skip(6);
            (fields.next().unwrap(), fields.next().unwrap())
        })
        .collect();
    let former = former.to_string();
    assert_eq!(issuers.len(), 2, "{csv}");
    assert_eq!(issuers[0].1, "Dora", "{csv}");
    assert_eq!(issuers[1], (former.as_str(), ""), "{csv}");
}

async fn purge(api: &Running, desk: &Desk<'_>) {
    let (status, requested) = desk
        .call(
            "POST",
            "/company/purge",
            Some(json!({ "channel": "whatsapp" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{requested}");
    let code = code_in(api.sent_with("company_purge_code").await.last().unwrap());
    let (status, _, confirmed) = api
        .call(
            "POST",
            "/auth/company-purge-confirmations",
            Some(&desk.token),
            None,
            Some(json!({ "purge_request_id": requested["data"]["id"], "code": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{confirmed}");
    api.dispatcher.deliver_pending().await;
    sqlx::query(
        "UPDATE party.company_purge_requests SET purge_at = now() - interval '1 minute'
         WHERE status = 'scheduled'",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    assert_eq!(
        party::start_scheduled_company_purges(api.pool.clone(), None)
            .await
            .unwrap(),
        1
    );
    api.dispatcher.deliver_pending().await;
    let built = data_export::build_company_exports(
        api.pool.clone(),
        None,
        Arc::new(crate::adapters::PartyCompanyDocument::new(api.pool.clone())),
        crate::adapters::company_data_sources(&api.pool),
        api.file_storage.clone(),
    )
    .await
    .unwrap();
    assert_eq!(built, 1);
    api.dispatcher.deliver_pending().await;
}

#[sqlx::test]
async fn purging_one_company_forgets_its_documents_and_pdfs_and_keeps_the_neighbor_s(pool: PgPool) {
    let api = Running::start(pool).await;
    let (owner, desk) = owner_desk(&api).await;
    let neighbor = second_company(&api, &owner).await;
    let mut keys = Vec::new();
    for (side, number, document) in [
        (&desk, "004/2026", "529.982.247-25"),
        (&neighbor, "009/2026", "111.444.777-35"),
    ] {
        side.fiscal_profile().await;
        let partner = side
            .partner("João da Silva", document, json!(["producer"]))
            .await;
        let contract = side.contract("purchase", number, &partner, json!({})).await;
        let template = side.published_template().await;
        let (status, issued) = side.issue(&template, &contract).await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        let file_id: Uuid = sqlx::query_scalar(
            "SELECT file_id FROM printable_forms.issued_forms WHERE company_id = $1",
        )
        .bind(side.company_id())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        keys.push(format!("printable_forms/{}/{file_id}", side.company));
    }

    purge(&api, &desk).await;

    for table in [
        "printable_forms.issued_forms",
        "printable_forms.templates",
        "printable_forms.template_versions",
        "printable_forms.form_counters",
    ] {
        let mine: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE company_id = $1"
        )))
        .bind(desk.company_id())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        let theirs: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE company_id = $1"
        )))
        .bind(neighbor.company_id())
        .fetch_one(&api.pool)
        .await
        .unwrap();
        assert_eq!(mine, 0, "{table}");
        assert!(theirs >= 1, "{table}");
    }
    assert!(api.file_storage.get(&keys[0]).await.unwrap().is_none());
    assert!(api.file_storage.get(&keys[1]).await.unwrap().is_some());
}

#[sqlx::test]
async fn an_issuer_without_read_has_no_manage_route(pool: PgPool) {
    let api = Running::start(pool).await;
    let (owner, desk, template, _, _) = seeded(&api).await;
    let issuer = restricted(
        &desk,
        &owner,
        1,
        "emissor@example.com",
        &["printable_form:issue"],
    )
    .await;
    let id = Uuid::now_v7();
    let mut widened = Vec::new();
    for (method, path, body) in [
        (
            "POST",
            "/printable-forms/templates".to_string(),
            Some(json!({ "name": "Novo", "kind": "document" })),
        ),
        (
            "POST",
            "/printable-forms/templates/document-preview".to_string(),
            Some(json!({ "definition": ac_71() })),
        ),
        (
            "PATCH",
            format!("/printable-forms/templates/{template}"),
            Some(json!({ "name": "Outro" })),
        ),
        (
            "DELETE",
            format!("/printable-forms/templates/{template}"),
            None,
        ),
        (
            "POST",
            format!("/printable-forms/templates/{template}/draft"),
            None,
        ),
        (
            "PUT",
            format!("/printable-forms/templates/{template}/draft"),
            Some(json!({ "definition": ac_71(), "row_version": 1 })),
        ),
        (
            "POST",
            format!("/printable-forms/templates/{template}/publish"),
            Some(json!({ "row_version": 1 })),
        ),
        (
            "POST",
            format!("/printable-forms/templates/{template}/archive"),
            None,
        ),
        (
            "POST",
            format!("/printable-forms/templates/{template}/reactivate"),
            None,
        ),
        (
            "POST",
            format!("/printable-forms/templates/{template}/copy"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/printable-forms/templates/{id}/draft"),
            None,
        ),
    ] {
        let (status, _) = issuer.call(method, &path, body).await;
        if status != StatusCode::FORBIDDEN {
            widened.push(format!("{method} {path}: {status}"));
        }
    }

    assert!(widened.is_empty(), "{}", widened.join("\n"));
    assert_eq!(count(&api.pool, "printable_forms.templates").await, 1);
}

#[sqlx::test]
async fn an_issuer_without_read_never_reaches_another_company_or_a_colleagues_document(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (owner, desk) = owner_desk(&api).await;
    let neighbor = second_company(&api, &owner).await;
    let mut ids = Vec::new();
    for (side, number, document) in [
        (&desk, "004/2026", "529.982.247-25"),
        (&neighbor, "009/2026", "111.444.777-35"),
    ] {
        side.fiscal_profile().await;
        let partner = side
            .partner("João da Silva", document, json!(["producer"]))
            .await;
        let contract = side.contract("purchase", number, &partner, json!({})).await;
        let template = side.published_template().await;
        let (status, issued) = side.issue(&template, &contract).await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        ids.push(issued["data"]["id"].as_str().unwrap().to_string());
    }
    let issuer = restricted(
        &desk,
        &owner,
        1,
        "emissor@example.com",
        &["printable_form:issue"],
    )
    .await;
    let outside = Desk {
        api: &api,
        token: issuer.token.clone(),
        company: neighbor.company.clone(),
    };

    let (status, listed) = issuer.call("GET", "/printable-forms/issued", None).await;
    let (own_company, _) = issuer
        .call("GET", &format!("/printable-forms/issued/{}", ids[0]), None)
        .await;
    let (theirs, _) = issuer
        .call("GET", &format!("/printable-forms/issued/{}", ids[1]), None)
        .await;
    let (other_list, _) = outside.call("GET", "/printable-forms/issued", None).await;
    let (other_get, _) = outside
        .call("GET", &format!("/printable-forms/issued/{}", ids[1]), None)
        .await;

    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["meta"]["total"], 0, "{listed}");
    assert_eq!(own_company, StatusCode::NOT_FOUND, "the owner's document");
    assert_eq!(theirs, StatusCode::NOT_FOUND);
    assert_eq!(other_list, StatusCode::FORBIDDEN);
    assert_eq!(other_get, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn an_issuer_without_read_sees_only_their_own_documents_through_every_route_and_filter(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (owner, desk, template, contract, owners) = seeded(&api).await;
    let permissions = ["printable_form:issue", "contract:read", "partner:read"];
    let first = restricted(&desk, &owner, 1, "um@example.com", &permissions).await;
    let second = restricted(&desk, &owner, 2, "dois@example.com", &permissions).await;
    let joao: Uuid = sqlx::query_scalar("SELECT id FROM party.partners WHERE company_id = $1")
        .bind(desk.company_id())
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let joao = joao.to_string();
    let other_contract = desk
        .contract("purchase", "005/2026", &joao, json!({}))
        .await;
    let mut mine = Vec::new();
    for _ in 0..2 {
        let (status, made) = first.issue(&template, &contract).await;
        assert_eq!(status, StatusCode::CREATED, "{made}");
        mine.push(made["data"]["id"].as_str().unwrap().to_string());
    }
    let (status, made) = second.issue(&template, &other_contract).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let colleagues = made["data"]["id"].as_str().unwrap().to_string();
    let colleagues_number = made["data"]["number"].clone();

    let ids = |body: &Value| -> Vec<String> {
        body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_string())
            .collect()
    };
    let (_, all_mine) = first.call("GET", "/printable-forms/issued", None).await;
    let (_, everything) = desk.call("GET", "/printable-forms/issued", None).await;
    let mut leaks = Vec::new();
    for query in [
        "search=005".to_string(),
        format!("number={colleagues_number}"),
        format!("template_id={template}"),
        "kind=document".to_string(),
        "from=2026-01-01&to=2026-12-31".to_string(),
        "from=2020-01-01".to_string(),
        "search=005&template_id=".to_string() + &template,
    ] {
        let (status, body) = first
            .call("GET", &format!("/printable-forms/issued?{query}"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{query} {body}");
        if ids(&body).contains(&colleagues) || ids(&body).contains(&owners) {
            leaks.push(format!("{query}: {body}"));
        }
        let total = body["meta"]["total"].as_i64().unwrap();
        if total != ids(&body).len() as i64 {
            leaks.push(format!(
                "{query}: total {total} counts rows beyond the page"
            ));
        }
    }
    let (_, by_colleague_text) = first
        .call("GET", "/printable-forms/issued?search=005", None)
        .await;
    let (_, owner_by_text) = desk
        .call("GET", "/printable-forms/issued?search=005", None)
        .await;
    let (_, page_two) = first
        .call("GET", "/printable-forms/issued?per_page=1&page=2", None)
        .await;
    let (_, page_three) = first
        .call("GET", "/printable-forms/issued?per_page=1&page=3", None)
        .await;
    let (hidden, hidden_body) = first
        .call(
            "GET",
            &format!("/printable-forms/issued/{colleagues}"),
            None,
        )
        .await;
    let (missing, missing_body) = first
        .call(
            "GET",
            &format!("/printable-forms/issued/{}", Uuid::now_v7()),
            None,
        )
        .await;
    let (hidden_pdf, hidden_pdf_body) = first
        .call(
            "GET",
            &format!("/printable-forms/issued/{colleagues}/pdf"),
            None,
        )
        .await;
    let (missing_pdf, missing_pdf_body) = first
        .call(
            "GET",
            &format!("/printable-forms/issued/{}/pdf", Uuid::now_v7()),
            None,
        )
        .await;
    let (owner_doc, _) = first
        .call("GET", &format!("/printable-forms/issued/{owners}"), None)
        .await;
    let (own_get, _) = first
        .call("GET", &format!("/printable-forms/issued/{}", mine[0]), None)
        .await;
    let (own_pdf, _) = first
        .call(
            "GET",
            &format!("/printable-forms/issued/{}/pdf", mine[0]),
            None,
        )
        .await;
    let (colleague_reads_own, _) = second
        .call(
            "GET",
            &format!("/printable-forms/issued/{colleagues}"),
            None,
        )
        .await;

    assert!(leaks.is_empty(), "{}", leaks.join("\n"));
    assert_eq!(all_mine["meta"]["total"], 2, "{all_mine}");
    let mut listed = ids(&all_mine);
    listed.sort();
    let mut expected = mine.clone();
    expected.sort();
    assert_eq!(listed, expected);
    assert_eq!(everything["meta"]["total"], 4, "a reader sees everything");
    assert_eq!(by_colleague_text["meta"]["total"], 0);
    assert_eq!(owner_by_text["meta"]["total"], 1);
    assert_eq!(page_two["meta"]["total"], 2);
    assert_eq!(ids(&page_two).len(), 1);
    assert_eq!(page_three["meta"]["total"], 2);
    assert!(ids(&page_three).is_empty());
    assert_eq!(hidden, StatusCode::NOT_FOUND);
    assert_eq!(
        hidden_body, missing_body,
        "the 404 does not tell the document exists"
    );
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert_eq!(hidden_pdf, StatusCode::NOT_FOUND);
    assert_eq!(hidden_pdf_body, missing_pdf_body);
    assert_eq!(missing_pdf, StatusCode::NOT_FOUND);
    assert_eq!(owner_doc, StatusCode::NOT_FOUND);
    assert_eq!(own_get, StatusCode::OK);
    assert_eq!(own_pdf, StatusCode::OK);
    assert_eq!(colleague_reads_own, StatusCode::OK);
}

#[sqlx::test]
async fn the_issue_date_filter_accepts_the_window_and_leap_days_and_refuses_the_rest(pool: PgPool) {
    let api = Running::start(pool).await;
    let (_, desk) = owner_desk(&api).await;
    let mut got = Vec::new();
    for (query, expected, field) in [
        ("from=2000-01-01&to=2000-01-01", StatusCode::OK, ""),
        ("from=2100-12-31", StatusCode::OK, ""),
        ("to=2100-12-31", StatusCode::OK, ""),
        ("from=2024-02-29&to=2024-02-29", StatusCode::OK, ""),
        ("from=1999-12-31", StatusCode::UNPROCESSABLE_ENTITY, "from"),
        ("to=1999-12-31", StatusCode::UNPROCESSABLE_ENTITY, "to"),
        ("from=2101-01-01", StatusCode::UNPROCESSABLE_ENTITY, "from"),
        ("to=2101-01-01", StatusCode::UNPROCESSABLE_ENTITY, "to"),
        ("from=2023-02-29", StatusCode::BAD_REQUEST, ""),
        ("to=2026-02-30", StatusCode::BAD_REQUEST, ""),
    ] {
        let (status, body) = desk
            .call("GET", &format!("/printable-forms/issued?{query}"), None)
            .await;
        if status != expected || (!field.is_empty() && body["error"]["field"] != field) {
            got.push(format!("{query}: {status} {body}"));
        }
    }

    assert!(got.is_empty(), "{}", got.join("\n"));
}

#[sqlx::test]
async fn the_issued_list_names_the_issuer_filters_by_brasilia_day_and_validates_the_period(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let (owner, desk, template, contract, owners) = seeded(&api).await;
    let issuer = restricted(
        &desk,
        &owner,
        1,
        "emissor@example.com",
        &["printable_form:issue", "contract:read", "partner:read"],
    )
    .await;
    let (status, made) = issuer.issue(&template, &contract).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let members = made["data"]["issued_by_name"].clone();
    let members_id = made["data"]["id"].as_str().unwrap().to_string();
    let (_, listed) = desk.call("GET", "/printable-forms/issued", None).await;
    let names: Vec<(String, Value)> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["id"].as_str().unwrap().to_string(),
                row["issued_by_name"].clone(),
            )
        })
        .collect();
    let (_, one) = desk
        .call(
            "GET",
            &format!("/printable-forms/issued/{members_id}"),
            None,
        )
        .await;
    let size: i32 =
        sqlx::query_scalar("SELECT file_size FROM printable_forms.issued_forms WHERE id = $1")
            .bind(members_id.parse::<Uuid>().unwrap())
            .fetch_one(&api.pool)
            .await
            .unwrap();
    sqlx::query("ALTER TABLE printable_forms.issued_forms DISABLE TRIGGER USER")
        .execute(&api.pool)
        .await
        .unwrap();
    for (id, at) in [
        (&owners, "2026-03-10T02:30:00Z"),
        (&members_id, "2026-03-10T03:00:00Z"),
    ] {
        sqlx::query(
            "UPDATE printable_forms.issued_forms SET issued_at = $2::timestamptz WHERE id = $1",
        )
        .bind(id.parse::<Uuid>().unwrap())
        .bind(at)
        .execute(&api.pool)
        .await
        .unwrap();
    }
    let ids_of = |body: &Value| -> Vec<String> {
        body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_string())
            .collect()
    };
    let (_, day_before) = desk
        .call(
            "GET",
            "/printable-forms/issued?from=2026-03-09&to=2026-03-09",
            None,
        )
        .await;
    let (_, day) = desk
        .call(
            "GET",
            "/printable-forms/issued?from=2026-03-10&to=2026-03-10",
            None,
        )
        .await;
    let (_, only_to) = desk
        .call("GET", "/printable-forms/issued?to=2026-03-09", None)
        .await;
    let (_, only_from) = desk
        .call("GET", "/printable-forms/issued?from=2026-03-10", None)
        .await;
    let (_, both) = desk
        .call(
            "GET",
            "/printable-forms/issued?from=2026-03-09&to=2026-03-10",
            None,
        )
        .await;
    let (reversed, reversed_body) = desk
        .call(
            "GET",
            "/printable-forms/issued?from=2026-03-10&to=2026-03-09",
            None,
        )
        .await;
    let (long, long_body) = desk
        .call(
            "GET",
            "/printable-forms/issued?from=2026-01-01&to=2027-01-02",
            None,
        )
        .await;
    let (year, _) = desk
        .call(
            "GET",
            "/printable-forms/issued?from=2026-01-01&to=2027-01-01",
            None,
        )
        .await;
    let (bad_from, _) = desk
        .call("GET", "/printable-forms/issued?from=2026-13-01", None)
        .await;
    let (bad_to, _) = desk
        .call("GET", "/printable-forms/issued?to=abc", None)
        .await;
    let mid = member_id(&api, &owner, &desk.company, issuer_user(&api).await).await;
    let (removed, _) = desk.call("DELETE", &format!("/members/{mid}"), None).await;
    let (_, after_removal) = desk
        .call(
            "GET",
            &format!("/printable-forms/issued/{members_id}"),
            None,
        )
        .await;

    assert_eq!(members, "Ana");
    assert!(
        names.contains(&(owners.clone(), json!("Dora"))),
        "{names:?}"
    );
    assert!(
        names.contains(&(members_id.clone(), json!("Ana"))),
        "{names:?}"
    );
    assert_eq!(one["data"]["file_size"], i64::from(size));
    assert_eq!(ids_of(&day_before), vec![owners.clone()]);
    assert_eq!(ids_of(&day), vec![members_id.clone()]);
    assert_eq!(ids_of(&only_to), vec![owners.clone()]);
    assert_eq!(ids_of(&only_from), vec![members_id.clone()]);
    assert_eq!(ids_of(&both), vec![members_id.clone(), owners.clone()]);
    assert_eq!(
        reversed,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{reversed_body}"
    );
    assert_eq!(reversed_body["error"]["field"], "to");
    assert_eq!(long, StatusCode::UNPROCESSABLE_ENTITY, "{long_body}");
    assert_eq!(long_body["error"]["field"], "to");
    assert_eq!(year, StatusCode::OK);
    assert_eq!(bad_from, StatusCode::BAD_REQUEST);
    assert_eq!(bad_to, StatusCode::BAD_REQUEST);
    assert_eq!(removed, StatusCode::OK);
    assert_eq!(after_removal["data"]["issued_by_name"], Value::Null);
    assert_eq!(after_removal["data"]["issued_by"], one["data"]["issued_by"]);
}

async fn issuer_user(api: &Running) -> Uuid {
    sqlx::query_scalar("SELECT id FROM party.users WHERE email = 'emissor@example.com'")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}
