use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use chrono::DateTime;
use serde_json::{Value, json};
use shared_kernel::storage::InMemoryFileStorage;
use shared_kernel::typeset::Typesetter;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, AssistantReach, Caller, CallerKind, UseCaseError};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::dto::TemplateData;
use super::{assistant_router, router};
use crate::application::definition::json::{document_definition_json, parse_document_definition};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::usecases::template::TemplateDetails;
use crate::enterprise::entities::template::{
    Template, TemplateName, TemplateState, TemplateVersion,
};
use crate::enterprise::services::fixtures::{ac_71, ac_72, designed};
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::template_kind::TemplateKind;

mod assistant;
mod images;

const MANAGE: &str = "printable_form_template:manage";
const ISSUE: &str = "printable_form:issue";
const READ: &str = "printable_form:read";
const APP_URL: &str = "https://app.example.com";

struct Directory(CompanyKind);

#[async_trait]
impl CompanyDirectory for Directory {
    async fn kind(&self, _company_id: Uuid) -> Result<Option<CompanyKind>, UseCaseError> {
        Ok(Some(self.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum As {
    Owner,
    Manager,
    Issuer,
    Reader,
    Nobody,
    Assistant,
    Key,
    OtherOwner,
}

struct Api {
    router: Router,
    pool: PgPool,
    typesetter: Typesetter,
    company: Uuid,
    other_company: Uuid,
    storage: Arc<InMemoryFileStorage>,
}

fn granted(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn ports(kind: CompanyKind) -> super::PrintableFormsPorts {
    let prints =
        Arc::new(crate::application::ports::fakes::print_sources::FakePrintSources::default());
    super::PrintableFormsPorts {
        company_directory: Arc::new(Directory(kind)),
        company_logos: Arc::new(
            crate::application::ports::fakes::company_logo_source::FakeCompanyLogoSource::default(),
        ),
        companies: prints.clone(),
        partners: prints.clone(),
        contracts: prints.clone(),
        contract_picker: prints,
        pdfs: Arc::new(crate::application::ports::fakes::pdf_store::FakePdfStore::default()),
        members: Arc::new(
            crate::application::ports::fakes::member_names::FakeMemberNames::default(),
        ),
        file_storage: Arc::new(InMemoryFileStorage::default()),
    }
}

async fn api(pool: PgPool) -> Api {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(&pool).await.unwrap();
    crate::migrate(&pool).await.unwrap();
    let typesetter = Typesetter::new(2)
        .unwrap()
        .with_compile_cap(Duration::from_secs(60));
    let storage = Arc::new(InMemoryFileStorage::default());
    Api {
        router: router(
            pool.clone(),
            super::PrintableFormsPorts {
                file_storage: storage.clone(),
                ..ports(CompanyKind::GrainMerchant)
            },
            typesetter.clone(),
            true,
            Some(APP_URL.to_string()),
        )
        .merge(assistant_router(pool.clone(), true)),
        pool,
        typesetter,
        company: Uuid::from_u128(0xC0),
        other_company: Uuid::from_u128(0xC1),
        storage,
    }
}

struct Reply {
    status: StatusCode,
    body: Value,
}

impl Reply {
    fn data(&self) -> &Value {
        &self.body["data"]
    }

    fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or("")
    }
}

impl Api {
    async fn call(&self, who: As, method: Method, uri: &str, body: Option<Value>) -> Reply {
        let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
        self.send(who, method, uri, "application/json", body).await
    }

    async fn send(
        &self,
        who: As,
        method: Method,
        uri: &str,
        content_type: &str,
        body: Body,
    ) -> Reply {
        let user = Uuid::from_u128(0xA0);
        let (caller, actor) = match who {
            As::Owner => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, self.company, true, BTreeSet::new()),
            ),
            As::Manager => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, self.company, false, granted(&[MANAGE])),
            ),
            As::Issuer => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, self.company, false, granted(&[ISSUE])),
            ),
            As::Reader => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, self.company, false, granted(&[READ])),
            ),
            As::Nobody => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, self.company, false, BTreeSet::new()),
            ),
            As::Assistant => {
                let connection = Uuid::now_v7();
                (
                    Caller::new(None, CallerKind::User(user)).with_assistant_connection(connection),
                    Actor::assistant(
                        None,
                        user,
                        self.company,
                        true,
                        granted(&[MANAGE, ISSUE, READ]),
                        AssistantReach::Member,
                        connection,
                    ),
                )
            }
            As::Key => {
                let key = Uuid::now_v7();
                (
                    Caller::new(None, CallerKind::Integration(key)),
                    Actor::integration(None, key, self.company, granted(&[MANAGE, ISSUE, READ])),
                )
            }
            As::OtherOwner => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, self.other_company, true, BTreeSet::new()),
            ),
        };
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", content_type)
            .body(body)
            .unwrap();
        request.extensions_mut().insert(caller);
        request.extensions_mut().insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn create(&self, name: &str) -> Uuid {
        let reply = self
            .call(
                As::Owner,
                Method::POST,
                "/printable-forms/templates",
                Some(json!({ "name": name, "kind": "document" })),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{:?}", reply.body);
        reply.data()["id"].as_str().unwrap().parse().unwrap()
    }

    async fn save(&self, id: Uuid, definition: Value, row_version: i64) -> Reply {
        self.call(
            As::Owner,
            Method::PUT,
            &format!("/printable-forms/templates/{id}/draft"),
            Some(json!({ "definition": definition, "row_version": row_version })),
        )
        .await
    }

    async fn publishable(&self, name: &str) -> Uuid {
        let id = self.create(name).await;
        let mut definition = document_definition_json(&ac_71(DataSource::PurchaseContract));
        definition["partner_role"] = json!("seller");
        let saved = self.save(id, definition, 1).await;
        assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
        let row_version = saved.data()["draft"]["row_version"].as_i64().unwrap();
        let published = self
            .call(
                As::Owner,
                Method::POST,
                &format!("/printable-forms/templates/{id}/publish"),
                Some(json!({ "row_version": row_version })),
            )
            .await;
        assert_eq!(published.status, StatusCode::OK, "{:?}", published.body);
        id
    }

    async fn events(&self) -> Vec<String> {
        let payloads: Vec<Value> =
            sqlx::query_scalar("SELECT payload FROM outbox.events ORDER BY created_at, id")
                .fetch_all(&self.pool)
                .await
                .unwrap();
        payloads
            .iter()
            .map(|payload| action_of(payload).unwrap_or_else(|| panic!("{payload}")))
            .collect()
    }
}

fn action_of(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => map
            .get("action")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| map.values().find_map(action_of)),
        _ => None,
    }
}

fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

fn empty_document() -> Value {
    json!({ "format": 1, "kind": "document", "data_source": "none", "partner_role": null,
            "free_fields": [], "body": [], "signatures": null })
}

fn text_document(paragraphs: Vec<Value>) -> Value {
    let mut definition = empty_document();
    definition["body"] = Value::Array(paragraphs);
    definition
}

fn unread_draft() -> Value {
    json!({ "number": 1, "row_version": 1, "definition_sha256": "0".repeat(64) })
}

fn text_insertion(text: &str) -> Value {
    json!({ "op": "insert_block", "position": 0, "block": paragraph(text) })
}

fn paragraph(text: &str) -> Value {
    json!({ "type": "paragraph", "align": "justify", "content": [ { "type": "text", "text": text } ] })
}

#[sqlx::test(migrations = false)]
async fn the_permission_matrix_of_every_route(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let template = format!("/printable-forms/templates/{id}");
    let empty = empty_document();
    let routes: Vec<(Method, String, Option<Value>, Vec<As>)> = {
        let any = vec![
            As::Owner,
            As::Manager,
            As::Issuer,
            As::Reader,
            As::Assistant,
        ];
        let manage = vec![As::Owner, As::Manager];
        let drafting = vec![As::Owner, As::Manager, As::Assistant];
        vec![
            (
                Method::GET,
                "/printable-forms/limits".into(),
                None,
                any.clone(),
            ),
            (
                Method::GET,
                "/printable-forms/document-catalog".into(),
                None,
                any.clone(),
            ),
            (
                Method::GET,
                "/printable-forms/templates".into(),
                None,
                any.clone(),
            ),
            (
                Method::POST,
                "/printable-forms/templates".into(),
                Some(json!({ "name": "Outro", "kind": "document" })),
                drafting.clone(),
            ),
            (Method::GET, template.clone(), None, any.clone()),
            (
                Method::PATCH,
                template.clone(),
                Some(json!({ "name": "Renomeado" })),
                manage.clone(),
            ),
            (Method::DELETE, template.clone(), None, manage.clone()),
            (
                Method::PUT,
                format!("{template}/draft"),
                Some(json!({ "definition": empty, "row_version": 1 })),
                manage.clone(),
            ),
            (
                Method::POST,
                format!("{template}/draft"),
                None,
                drafting.clone(),
            ),
            (
                Method::PATCH,
                format!("{template}/draft"),
                Some(json!({ "draft": unread_draft(), "changes": [text_insertion("Novo")] })),
                drafting.clone(),
            ),
            (
                Method::POST,
                format!("{template}/draft/edit-preview"),
                Some(json!({ "changes": [text_insertion("Novo")] })),
                drafting.clone(),
            ),
            (
                Method::GET,
                format!("{template}/image-link"),
                None,
                drafting,
            ),
            (
                Method::DELETE,
                format!("{template}/draft"),
                None,
                manage.clone(),
            ),
            (
                Method::POST,
                format!("{template}/publish"),
                Some(json!({ "row_version": 1 })),
                manage.clone(),
            ),
            (
                Method::POST,
                format!("{template}/archive"),
                None,
                manage.clone(),
            ),
            (
                Method::POST,
                format!("{template}/reactivate"),
                None,
                manage.clone(),
            ),
            (
                Method::POST,
                format!("{template}/copy"),
                Some(json!({})),
                manage.clone(),
            ),
            (
                Method::GET,
                format!("{template}/versions/1"),
                None,
                any.clone(),
            ),
            (
                Method::POST,
                "/printable-forms/templates/document-preview".into(),
                Some(json!({ "definition": empty })),
                manage.clone(),
            ),
            (
                Method::POST,
                "/printable-forms/templates/convert-definition".into(),
                Some(json!({ "definition": empty })),
                manage,
            ),
        ]
    };
    for (method, uri, body, allowed) in routes {
        for who in [
            As::Owner,
            As::Manager,
            As::Issuer,
            As::Reader,
            As::Nobody,
            As::Assistant,
            As::Key,
        ] {
            let reply = api.call(who, method.clone(), &uri, body.clone()).await;
            if allowed.contains(&who) {
                assert_ne!(
                    reply.status,
                    StatusCode::FORBIDDEN,
                    "{method} {uri} as {who:?}"
                );
                assert_ne!(
                    reply.status,
                    StatusCode::UNAUTHORIZED,
                    "{method} {uri} as {who:?}"
                );
            } else {
                assert_eq!(
                    reply.status,
                    StatusCode::FORBIDDEN,
                    "{method} {uri} as {who:?}"
                );
                assert_eq!(reply.code(), "forbidden", "{method} {uri} as {who:?}");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_without_a_company_actor_is_refused_before_any_work(pool: PgPool) {
    let api = api(pool).await;
    let request = Request::builder()
        .method(Method::GET)
        .uri("/printable-forms/limits")
        .body(Body::empty())
        .unwrap();
    let response = api.router.clone().oneshot(request).await.unwrap();
    assert!(response.status().is_client_error() || response.status().is_server_error());
    assert_ne!(response.status(), StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn the_success_shapes_are_data_and_data_with_meta(pool: PgPool) {
    let api = api(pool).await;
    let created = api
        .call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates",
            Some(json!({ "name": "Contrato de compra", "kind": "document" })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(keys(&created.body), ["data"]);
    let expected = [
        "archived",
        "copied_from_id",
        "data_source",
        "draft",
        "has_draft",
        "id",
        "issued_count",
        "kind",
        "name",
        "published",
        "published_version",
        "required_permissions",
        "status",
    ];
    assert_eq!(keys(created.data()), expected);
    assert_eq!(created.data()["status"], "draft");
    assert_eq!(created.data()["kind"], "document");
    assert_eq!(created.data()["data_source"], "none");
    assert_eq!(created.data()["published"], Value::Null);
    assert_eq!(created.data()["copied_from_id"], Value::Null);
    assert_eq!(created.data()["issued_count"], 0);
    assert_eq!(created.data()["required_permissions"], json!([]));
    assert_eq!(
        keys(&created.data()["draft"]),
        [
            "definition",
            "edited_by_assistant",
            "number",
            "row_version",
            "updated_at"
        ]
    );
    assert_eq!(created.data()["draft"]["number"], 1);
    assert_eq!(created.data()["draft"]["definition"], empty_document());

    let listed = api
        .call(As::Manager, Method::GET, "/printable-forms/templates", None)
        .await;
    assert_eq!(keys(&listed.body), ["data", "meta"]);
    assert_eq!(keys(&listed.body["meta"]), ["page", "per_page", "total"]);
    assert_eq!(listed.body["meta"]["total"], 1);
    assert_eq!(
        keys(&listed.data()[0]),
        [
            "archived",
            "data_source",
            "has_draft",
            "id",
            "issued_count",
            "kind",
            "name",
            "published_version",
            "required_permissions",
            "status"
        ]
    );

    for uri in [
        "/printable-forms/limits",
        "/printable-forms/document-catalog",
    ] {
        let reply = api.call(As::Reader, Method::GET, uri, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{uri}");
        assert_eq!(keys(&reply.body), ["data"], "{uri}");
    }
    let limits = api
        .call(As::Reader, Method::GET, "/printable-forms/limits", None)
        .await;
    assert_eq!(limits.data()["document"]["chars"], 50_000);
    assert_eq!(limits.data()["document"]["chips"], 300);
    assert_eq!(limits.data()["document"]["free_fields"], 30);
    assert_eq!(limits.data()["designed_format"], true);
    assert_eq!(
        limits.data()["designed"],
        json!({
            "images": 10, "image_width_mm": { "min": 10, "max": 160 }, "table_columns": 6,
            "table_rows": 60, "table_cells": 200, "document_cells": 400
        })
    );
    let catalog = api
        .call(
            As::Issuer,
            Method::GET,
            "/printable-forms/document-catalog",
            None,
        )
        .await;
    assert!(catalog.data()["groups"].is_array());
}

#[sqlx::test(migrations = false)]
async fn the_bodyless_successes_are_204_and_errors_use_the_error_envelope(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let deleted = api
        .call(
            As::Owner,
            Method::DELETE,
            &format!("/printable-forms/templates/{id}"),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(deleted.body, Value::Null);
    let gone = api
        .call(
            As::Owner,
            Method::GET,
            &format!("/printable-forms/templates/{id}"),
            None,
        )
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    assert_eq!(keys(&gone.body), ["error"]);
    assert_eq!(gone.code(), "not_found");
    assert!(gone.body["error"]["message"].is_string());

    let malformed = api
        .call(
            As::Owner,
            Method::POST,
            "/printable-forms/templates",
            Some(json!({ "name": "x" })),
        )
        .await;
    assert_eq!(malformed.status, StatusCode::BAD_REQUEST);
    let unknown_field = api
        .call(
            As::Owner,
            Method::POST,
            "/printable-forms/templates",
            Some(json!({ "name": "x", "kind": "document", "extra": 1 })),
        )
        .await;
    assert_eq!(unknown_field.status, StatusCode::BAD_REQUEST);
    let bad_id = api
        .call(
            As::Owner,
            Method::GET,
            "/printable-forms/templates/not-a-uuid",
            None,
        )
        .await;
    assert_eq!(bad_id.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn a_never_published_template_is_404_for_read_and_issue_and_200_for_manage(pool: PgPool) {
    let api = api(pool).await;
    let draft_only = api.create("Rascunho").await;
    let published = api.publishable("Publicado").await;
    let draft_uri = format!("/printable-forms/templates/{draft_only}");
    for who in [As::Reader, As::Issuer] {
        let reply = api.call(who, Method::GET, &draft_uri, None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{who:?}");
        assert_eq!(reply.code(), "not_found");
    }
    for who in [As::Manager, As::Owner] {
        let reply = api.call(who, Method::GET, &draft_uri, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{who:?}");
        assert_eq!(reply.data()["draft"]["number"], 1);
    }
    let read = api
        .call(
            As::Reader,
            Method::GET,
            &format!("/printable-forms/templates/{published}"),
            None,
        )
        .await;
    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(read.data()["status"], "published");
    assert_eq!(
        read.data()["draft"],
        Value::Null,
        "read never sees the draft"
    );
    assert_eq!(read.data()["published"]["number"], 1);
    assert_eq!(
        read.data()["required_permissions"],
        json!(["contract:read", "partner:read"])
    );
}

#[sqlx::test(migrations = false)]
async fn a_template_with_a_draft_this_release_cannot_read_opens_but_is_never_edited(pool: PgPool) {
    let api = api(pool.clone()).await;
    let id = api.publishable("Contrato").await;
    let uri = format!("/printable-forms/templates/{id}");
    let started = api
        .call(As::Manager, Method::POST, &format!("{uri}/draft"), None)
        .await;
    assert!(started.status.is_success());
    sqlx::query(
        "UPDATE printable_forms.template_versions
         SET definition = '{\"format\": 99, \"kind\": \"document\", \"data_source\": \"none\"}'
         WHERE status = 'draft'",
    )
    .execute(&pool)
    .await
    .unwrap();

    for who in [As::Manager, As::Reader, As::Issuer] {
        let reply = api.call(who, Method::GET, &uri, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{who:?}");
        assert_eq!(reply.data()["has_draft"], true);
        assert_eq!(reply.data()["draft"], Value::Null);
        assert_eq!(reply.data()["published"]["number"], 1);
    }
    let edited = api
        .call(As::Manager, Method::POST, &format!("{uri}/draft"), None)
        .await;
    assert_eq!(edited.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(edited.body["error"]["code"], "template_newer_format");
}

#[sqlx::test(migrations = false)]
async fn an_archived_template_is_200_for_read_and_issue_with_archived_true(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let uri = format!("/printable-forms/templates/{id}");
    let archived = api
        .call(As::Manager, Method::POST, &format!("{uri}/archive"), None)
        .await;
    assert_eq!(archived.status, StatusCode::OK);
    assert_eq!(archived.data()["archived"], true);
    for who in [As::Reader, As::Issuer, As::Manager] {
        let reply = api.call(who, Method::GET, &uri, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{who:?}");
        assert_eq!(reply.data()["archived"], true);
    }
    let usable = api
        .call(
            As::Reader,
            Method::GET,
            "/printable-forms/templates?usable=true",
            None,
        )
        .await;
    assert_eq!(usable.body["meta"]["total"], 0);
    let all = api
        .call(As::Manager, Method::GET, "/printable-forms/templates", None)
        .await;
    assert_eq!(all.body["meta"]["total"], 1);
    let reactivated = api
        .call(
            As::Manager,
            Method::POST,
            &format!("{uri}/reactivate"),
            None,
        )
        .await;
    assert_eq!(reactivated.status, StatusCode::OK);
    assert_eq!(reactivated.data()["archived"], false);
}

#[sqlx::test(migrations = false)]
async fn read_and_issue_list_only_usable_templates_and_manage_lists_everything(pool: PgPool) {
    let api = api(pool).await;
    api.create("So rascunho").await;
    api.publishable("Pronto").await;
    let list = |who| api.call(who, Method::GET, "/printable-forms/templates", None);
    assert_eq!(list(As::Manager).await.body["meta"]["total"], 2);
    for who in [As::Reader, As::Issuer] {
        let reply = list(who).await;
        assert_eq!(reply.body["meta"]["total"], 1, "{who:?}");
        assert_eq!(reply.data()[0]["name"], "Pronto");
    }
    let filtered = api
        .call(
            As::Reader,
            Method::GET,
            "/printable-forms/templates?kind=document&data_source=purchase_contract&usable=true",
            None,
        )
        .await;
    assert_eq!(filtered.body["meta"]["total"], 1);
    let none = api
        .call(
            As::Reader,
            Method::GET,
            "/printable-forms/templates?data_source=partner",
            None,
        )
        .await;
    assert_eq!(none.body["meta"]["total"], 0);
    let bad = api
        .call(
            As::Manager,
            Method::GET,
            "/printable-forms/templates?status=nope",
            None,
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn another_companys_template_is_404_on_every_route(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let template = format!("/printable-forms/templates/{id}");
    let routes = [
        (Method::GET, template.clone(), None),
        (
            Method::PATCH,
            template.clone(),
            Some(json!({ "name": "X" })),
        ),
        (Method::DELETE, template.clone(), None),
        (Method::POST, format!("{template}/draft"), None),
        (Method::DELETE, format!("{template}/draft"), None),
        (
            Method::PUT,
            format!("{template}/draft"),
            Some(json!({ "definition": empty_document(), "row_version": 1 })),
        ),
        (
            Method::POST,
            format!("{template}/publish"),
            Some(json!({ "row_version": 1 })),
        ),
        (Method::POST, format!("{template}/archive"), None),
        (Method::POST, format!("{template}/reactivate"), None),
        (Method::POST, format!("{template}/copy"), Some(json!({}))),
        (Method::GET, format!("{template}/versions/1"), None),
    ];
    for (method, uri, body) in routes {
        let reply = api.call(As::OtherOwner, method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert_eq!(reply.code(), "not_found");
    }
    let listed = api
        .call(
            As::OtherOwner,
            Method::GET,
            "/printable-forms/templates",
            None,
        )
        .await;
    assert_eq!(listed.body["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_draft_save_with_a_stale_row_version_is_409_conflict(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let first = api
        .save(id, text_document(vec![paragraph("Primeira")]), 1)
        .await;
    assert_eq!(first.status, StatusCode::OK, "{:?}", first.body);
    let bumped = first.data()["draft"]["row_version"].as_i64().unwrap();
    assert!(bumped > 1);

    let stale = api
        .save(id, text_document(vec![paragraph("Segunda")]), 1)
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.code(), "conflict");
    assert_eq!(
        stale.body["error"]["message"],
        "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual."
    );
    let current = api
        .call(
            As::Owner,
            Method::GET,
            &format!("/printable-forms/templates/{id}"),
            None,
        )
        .await;
    assert_eq!(
        current.data()["draft"]["definition"]["body"][0]["content"][0]["text"],
        "Primeira",
        "a refused save stores nothing"
    );
    assert_eq!(current.data()["draft"]["row_version"], bumped);

    let publish = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{id}/publish"),
            Some(json!({ "row_version": 1 })),
        )
        .await;
    assert_eq!(publish.status, StatusCode::CONFLICT);
    assert_eq!(publish.code(), "conflict");
    let ok = api
        .save(id, text_document(vec![paragraph("Terceira")]), bumped)
        .await;
    assert_eq!(ok.status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn a_draft_save_stores_an_incomplete_document_and_refuses_a_bad_one_with_details(
    pool: PgPool,
) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let incomplete = api.save(id, empty_document(), 1).await;
    assert_eq!(incomplete.status, StatusCode::OK, "an empty body is saved");

    let version = incomplete.data()["draft"]["row_version"].as_i64().unwrap();
    let mut bad = text_document(vec![paragraph("a\tb")]);
    bad["partner_role"] = json!("seller");
    let refused = api.save(id, bad, version).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.code(), "invalid");
    let details = refused.body["error"]["details"].as_array().unwrap();
    let paths: Vec<&str> = details
        .iter()
        .map(|detail| detail["path"].as_str().unwrap())
        .collect();
    assert!(paths.contains(&"partner_role"), "{paths:?}");
    assert!(paths.contains(&"body.0.content.0"), "{paths:?}");
    let offset = details
        .iter()
        .find(|detail| detail["path"] == "body.0.content.0")
        .unwrap();
    assert_eq!(offset["offset"], 1);
    assert_eq!(refused.body["error"]["field"], paths[0]);
}

#[sqlx::test(migrations = false)]
async fn publish_answers_422_with_every_incomplete_item_at_once_and_stores_nothing(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let mut body = vec![json!({ "type": "paragraph", "align": "left", "content": [
        { "type": "free_field", "id": "f_bbbbbbbb" },
        { "type": "variable", "key": "contract.number" } ] })];
    for _ in 0..10 {
        body.push(json!({ "type": "page_break" }));
    }
    let mut definition = text_document(body);
    definition["data_source"] = json!("partner");
    definition["partner_role"] = json!("partner");
    definition["free_fields"] = json!([
        { "id": "f_aaaaaaaa", "label": "", "type": "money", "required": false }
    ]);
    definition["signatures"] = json!({ "lines": [ { "label": [], "caption": [] } ] });
    let saved = api.save(id, definition, 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
    let row_version = saved.data()["draft"]["row_version"].as_i64().unwrap();

    let publish = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{id}/publish"),
            Some(json!({ "row_version": row_version })),
        )
        .await;
    assert_eq!(publish.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(publish.code(), "invalid");
    assert_eq!(
        publish.body["error"]["message"],
        "O modelo tem itens incompletos."
    );
    let paths: BTreeSet<&str> = publish.body["error"]["details"]
        .as_array()
        .unwrap()
        .iter()
        .map(|detail| detail["path"].as_str().unwrap())
        .collect();
    for expected in [
        "body.0.content.0",
        "body.0.content.1",
        "free_fields.f_aaaaaaaa.label",
        "signatures.lines.0.label",
        "body",
    ] {
        assert!(paths.contains(expected), "{expected} in {paths:?}");
    }
    let after = api
        .call(
            As::Owner,
            Method::GET,
            &format!("/printable-forms/templates/{id}"),
            None,
        )
        .await;
    assert_eq!(after.data()["status"], "draft");
    assert_eq!(after.data()["published"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn publish_of_a_complete_draft_is_200_and_the_published_version_is_frozen(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let uri = format!("/printable-forms/templates/{id}");
    let got = api.call(As::Manager, Method::GET, &uri, None).await;
    assert_eq!(got.data()["status"], "published");
    assert_eq!(got.data()["published_version"], 1);
    assert_eq!(got.data()["has_draft"], false);
    assert_eq!(got.data()["draft"], Value::Null);
    assert_eq!(got.data()["data_source"], "purchase_contract");

    let version = api
        .call(As::Reader, Method::GET, &format!("{uri}/versions/1"), None)
        .await;
    assert_eq!(version.status, StatusCode::OK);
    assert_eq!(
        keys(version.data()),
        ["definition", "layout_revision", "number"]
    );
    assert_eq!(version.data()["layout_revision"], 1);
    let missing = api
        .call(As::Reader, Method::GET, &format!("{uri}/versions/2"), None)
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    let again = api
        .call(
            As::Owner,
            Method::POST,
            &format!("{uri}/publish"),
            Some(json!({ "row_version": 1 })),
        )
        .await;
    assert!(
        again.status.is_client_error(),
        "no draft to publish: {:?}",
        again.body
    );

    let new_draft = api
        .call(As::Owner, Method::POST, &format!("{uri}/draft"), None)
        .await;
    assert_eq!(new_draft.status, StatusCode::CREATED);
    assert_eq!(new_draft.data()["draft"]["number"], 2);
    assert_eq!(new_draft.data()["published_version"], 1);
    let discarded = api
        .call(As::Owner, Method::DELETE, &format!("{uri}/draft"), None)
        .await;
    assert_eq!(discarded.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrations = false)]
async fn a_name_in_use_is_409_with_the_conflicting_template_id_on_create_rename_copy_and_reactivate(
    pool: PgPool,
) {
    let api = api(pool).await;
    let holder = api.create("Contrato").await;
    let other = api.create("Outro").await;

    let created = api
        .call(
            As::Owner,
            Method::POST,
            "/printable-forms/templates",
            Some(json!({ "name": "  contrato ", "kind": "document" })),
        )
        .await;
    let renamed = api
        .call(
            As::Owner,
            Method::PATCH,
            &format!("/printable-forms/templates/{other}"),
            Some(json!({ "name": "CONTRATO" })),
        )
        .await;
    let copied = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{other}/copy"),
            Some(json!({ "name": "Contrato" })),
        )
        .await;
    for (label, reply) in [("create", created), ("rename", renamed), ("copy", copied)] {
        assert_eq!(reply.status, StatusCode::CONFLICT, "{label}");
        assert_eq!(reply.code(), "template_name_in_use", "{label}");
        assert_eq!(reply.body["error"]["field"], "name", "{label}");
        assert_eq!(
            reply.body["error"]["conflicting_template_id"],
            holder.to_string(),
            "{label}"
        );
        assert_eq!(
            reply.body["error"]["message"], "Já existe um modelo com este nome.",
            "{label}"
        );
    }

    let archived = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{holder}/archive"),
            None,
        )
        .await;
    assert_eq!(archived.status, StatusCode::OK);
    let replacement = api.create("Contrato").await;
    let reactivated = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{holder}/reactivate"),
            None,
        )
        .await;
    assert_eq!(reactivated.status, StatusCode::CONFLICT);
    assert_eq!(reactivated.code(), "template_name_in_use");
    assert_eq!(
        reactivated.body["error"]["conflicting_template_id"],
        replacement.to_string()
    );
}

#[sqlx::test(migrations = false)]
async fn create_refuses_a_form_a_blank_name_and_a_long_name_with_422_on_the_field(pool: PgPool) {
    let api = api(pool).await;
    let create = |name: String, kind: &'static str| {
        api.call(
            As::Owner,
            Method::POST,
            "/printable-forms/templates",
            Some(json!({ "name": name, "kind": kind })),
        )
    };
    let form = create("Ficha".into(), "form").await;
    assert_eq!(form.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(form.body["error"]["field"], "kind");
    assert_eq!(
        form.body["error"]["message"],
        "Este tipo de modelo ainda não está disponível."
    );
    let blank = create("   ".into(), "document").await;
    assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(blank.body["error"]["field"], "name");
    assert_eq!(
        create("a".repeat(60), "document").await.status,
        StatusCode::CREATED
    );
    let long = create("a".repeat(61), "document").await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        long.body["error"]["message"],
        "O nome pode ter no máximo 60 caracteres."
    );
}

#[sqlx::test(migrations = false)]
async fn the_builder_preview_of_a_small_document_has_its_page_count_and_the_warnings(pool: PgPool) {
    let api = api(pool).await;
    let reply = api
        .call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": empty_document() })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);
    assert_eq!(
        keys(reply.data()),
        [
            "details",
            "page_count",
            "page_starts",
            "pages",
            "too_long",
            "warnings"
        ]
    );
    assert_eq!(reply.data()["page_count"], 1);
    assert_eq!(reply.data()["too_long"], false);
    assert_eq!(reply.data()["pages"].as_array().unwrap().len(), 1);
    assert!(
        reply.data()["pages"][0]
            .as_str()
            .unwrap()
            .starts_with("<svg")
    );
    assert_eq!(reply.data()["details"][0]["path"], "body");
    assert_eq!(
        reply.data()["details"][0]["message"],
        "Escreva o texto do documento."
    );

    let invalid = api
        .call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": text_document(vec![paragraph("a\u{200B}")]) })),
        )
        .await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid.code(), "invalid");
}

#[sqlx::test(migrations = false)]
async fn the_conversion_answers_the_designed_definition_and_stores_nothing(pool: PgPool) {
    let api = api(pool.clone()).await;
    let convert = |definition: Value| {
        api.call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates/convert-definition",
            Some(json!({ "definition": definition })),
        )
    };
    let definition = document_definition_json(&ac_71(DataSource::SaleContract));
    let converted = convert(definition.clone()).await;
    assert_eq!(converted.status, StatusCode::OK, "{:?}", converted.body);
    let answer = &converted.data()["definition"];
    assert_eq!(answer["format"], 2);
    assert_eq!(answer["style"]["preset"], "classico");
    assert_eq!(answer["body"], definition["body"]);

    let refused = convert(text_document(vec![paragraph("a\u{200B}")])).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.code(), "invalid");
    assert!(refused.body["error"]["details"][0]["path"].is_string());

    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.templates")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrations = false)]
async fn the_builder_preview_has_a_null_page_count_when_the_tree_was_cut(pool: PgPool) {
    let api = api(pool).await;
    let mut body = vec![paragraph("Início")];
    for _ in 0..10 {
        body.push(json!({ "type": "page_break" }));
        body.push(paragraph("Mais"));
    }
    let reply = api
        .call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": text_document(body) })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);
    assert_eq!(reply.data()["too_long"], true);
    assert_eq!(reply.data()["page_count"], Value::Null);
    assert_eq!(reply.data()["pages"].as_array().unwrap().len(), 10);
}

#[sqlx::test(migrations = false)]
async fn the_builder_preview_counts_pages_when_the_text_alone_passes_ten(pool: PgPool) {
    let api = api(pool).await;
    let words = "colheita armazenagem contrato produtor safra "
        .chars()
        .cycle()
        .take(2_900)
        .collect::<String>();
    let body: Vec<Value> = (0..16).map(|_| paragraph(&words)).collect();
    let reply = api
        .call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": text_document(body) })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);
    assert_eq!(reply.data()["too_long"], true);
    assert!(reply.data()["page_count"].as_u64().unwrap() > 10);
    assert_eq!(reply.data()["pages"].as_array().unwrap().len(), 10);
}

#[sqlx::test(migrations = false)]
async fn a_busy_company_gets_503_render_busy_on_preview_and_publish_after_the_wait(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let mut definition = document_definition_json(&ac_72());
    definition["partner_role"] = json!("producer");
    let saved = api.save(id, definition.clone(), 1).await;
    assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.body);
    let row_version = saved.data()["draft"]["row_version"].as_i64().unwrap();

    let held = api
        .typesetter
        .permit(api.company, Duration::from_secs(5))
        .await
        .unwrap();
    let started = Instant::now();
    let preview = api
        .call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": definition })),
        )
        .await;
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert_eq!(preview.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(preview.code(), "render_busy");
    assert_eq!(
        preview.body["error"]["message"],
        "O sistema está ocupado. Tente de novo em instantes."
    );

    let publish = api
        .call(
            As::Manager,
            Method::POST,
            &format!("/printable-forms/templates/{id}/publish"),
            Some(json!({ "row_version": row_version })),
        )
        .await;
    assert_eq!(publish.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(publish.code(), "render_busy");

    let other_company = api
        .call(
            As::OtherOwner,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": empty_document() })),
        )
        .await;
    assert_eq!(
        other_company.status,
        StatusCode::OK,
        "another company is not blocked"
    );

    drop(held);
    let after = api
        .call(
            As::Manager,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": empty_document() })),
        )
        .await;
    assert_eq!(after.status, StatusCode::OK);
    let still_draft = api
        .call(
            As::Manager,
            Method::GET,
            &format!("/printable-forms/templates/{id}"),
            None,
        )
        .await;
    assert_eq!(
        still_draft.data()["status"],
        "draft",
        "a busy publish stores nothing"
    );
}

#[sqlx::test(migrations = false)]
async fn every_write_records_its_action_in_the_outbox(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let uri = format!("/printable-forms/templates/{id}");
    api.call(
        As::Owner,
        Method::PATCH,
        &uri,
        Some(json!({ "name": "Novo nome" })),
    )
    .await;
    api.call(
        As::Owner,
        Method::POST,
        &format!("{uri}/copy"),
        Some(json!({})),
    )
    .await;
    api.call(As::Owner, Method::POST, &format!("{uri}/archive"), None)
        .await;
    api.call(As::Owner, Method::POST, &format!("{uri}/reactivate"), None)
        .await;
    let doomed = api.create("Descartavel").await;
    api.call(
        As::Owner,
        Method::DELETE,
        &format!("/printable-forms/templates/{doomed}"),
        None,
    )
    .await;
    let events = api.events().await;
    for action in [
        "printable_forms.template.create",
        "printable_forms.template.publish",
        "printable_forms.template.rename",
        "printable_forms.template.copy",
        "printable_forms.template.archive",
        "printable_forms.template.reactivate",
        "printable_forms.template.delete",
    ] {
        assert!(
            events.iter().any(|event| event == action),
            "{action} in {events:?}"
        );
    }
    let before = api.events().await.len();
    api.call(As::Reader, Method::GET, &uri, None).await;
    api.call(
        As::Nobody,
        Method::PATCH,
        &uri,
        Some(json!({ "name": "Y" })),
    )
    .await;
    api.save(id, empty_document(), 99).await;
    assert_eq!(
        api.events().await.len(),
        before,
        "reads and refusals record nothing"
    );
}

#[sqlx::test(migrations = false)]
async fn discarding_a_draft_is_audited_with_the_name_of_ac_41(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let uri = format!("/printable-forms/templates/{id}");
    api.call(As::Owner, Method::POST, &format!("{uri}/draft"), None)
        .await;
    api.call(As::Owner, Method::DELETE, &format!("{uri}/draft"), None)
        .await;
    assert!(
        api.events()
            .await
            .iter()
            .any(|event| event == "printable_forms.template.draft.discard")
    );
}

#[sqlx::test(migrations = false)]
async fn the_audit_carries_ids_names_and_numbers_never_the_text_of_the_document(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato secreto").await;
    let saved = api
        .save(
            id,
            text_document(vec![paragraph("Texto confidencial do contrato")]),
            1,
        )
        .await;
    let row_version = saved.data()["draft"]["row_version"].as_i64().unwrap();
    api.call(
        As::Owner,
        Method::POST,
        &format!("/printable-forms/templates/{id}/publish"),
        Some(json!({ "row_version": row_version })),
    )
    .await;
    let payloads: Vec<Value> =
        sqlx::query_scalar("SELECT payload FROM outbox.events ORDER BY created_at, id")
            .fetch_all(&api.pool)
            .await
            .unwrap();
    assert_eq!(payloads.len(), 2, "create and publish only");
    for payload in &payloads {
        assert!(!payload.to_string().contains("confidencial"), "{payload}");
    }
    let find = |wanted: &str| {
        payloads
            .iter()
            .find(|payload| action_of(payload).as_deref() == Some(wanted))
            .unwrap()
    };
    let created = find("printable_forms.template.create");
    let body = created.get("payload").unwrap_or(created);
    assert_eq!(body["after"]["name"], "Contrato secreto");
    assert_eq!(body["after"]["kind"], "document");
    assert_eq!(body["personal_fields"], json!(["/name"]));
    assert_eq!(body["entity"], "template");
    assert_eq!(body["entity_id"], id.to_string());
    let published = find("printable_forms.template.publish");
    let body = published.get("payload").unwrap_or(published);
    assert_eq!(body["after"]["number"], 1);
    assert_eq!(body["after"]["layout_revision"], 1);
    assert_eq!(body["after"]["data_source"], "none");
}

#[sqlx::test(migrations = false)]
async fn a_published_template_cannot_be_deleted_and_the_only_draft_cannot_be_discarded(
    pool: PgPool,
) {
    let api = api(pool).await;
    let published = api.publishable("Publicado").await;
    let delete = api
        .call(
            As::Owner,
            Method::DELETE,
            &format!("/printable-forms/templates/{published}"),
            None,
        )
        .await;
    assert!(delete.status.is_client_error(), "{:?}", delete.body);
    assert_ne!(delete.status, StatusCode::NOT_FOUND);
    let still = api
        .call(
            As::Owner,
            Method::GET,
            &format!("/printable-forms/templates/{published}"),
            None,
        )
        .await;
    assert_eq!(still.status, StatusCode::OK);

    let draft_only = api.create("Rascunho").await;
    let discard = api
        .call(
            As::Owner,
            Method::DELETE,
            &format!("/printable-forms/templates/{draft_only}/draft"),
            None,
        )
        .await;
    assert_eq!(discard.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(discard.code(), "invalid");
    assert_eq!(
        discard.body["error"]["message"],
        "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo."
    );
}

#[sqlx::test(migrations = false)]
async fn a_copy_keeps_the_kind_and_the_definition_and_points_to_its_source(pool: PgPool) {
    let api = api(pool).await;
    let id = api.publishable("Contrato").await;
    let copy = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{id}/copy"),
            Some(json!({ "name": "Contrato (cópia)" })),
        )
        .await;
    assert_eq!(copy.status, StatusCode::CREATED, "{:?}", copy.body);
    assert_eq!(copy.data()["name"], "Contrato (cópia)");
    assert_eq!(copy.data()["kind"], "document");
    assert_eq!(copy.data()["copied_from_id"], id.to_string());
    assert_eq!(copy.data()["status"], "draft");
    let source = api
        .call(
            As::Owner,
            Method::GET,
            &format!("/printable-forms/templates/{id}"),
            None,
        )
        .await;
    assert_eq!(
        copy.data()["draft"]["definition"],
        source.data()["published"]["definition"]
    );
    let unnamed = api
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{id}/copy"),
            None,
        )
        .await;
    assert_eq!(
        unnamed.status,
        StatusCode::CONFLICT,
        "the default name was taken above"
    );
    assert_eq!(
        unnamed.body["error"]["conflicting_template_id"],
        copy.data()["id"],
        "the default copy name is the one just used"
    );
}

#[sqlx::test(migrations = false)]
async fn renaming_to_the_same_name_in_another_case_is_allowed(pool: PgPool) {
    let api = api(pool).await;
    let id = api.create("Contrato").await;
    let renamed = api
        .call(
            As::Owner,
            Method::PATCH,
            &format!("/printable-forms/templates/{id}"),
            Some(json!({ "name": "CONTRATO" })),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{:?}", renamed.body);
    assert_eq!(renamed.data()["name"], "CONTRATO");
}

#[sqlx::test(migrations = false)]
async fn a_purchase_contract_on_a_farm_is_404_on_draft_save_publish_and_preview(pool: PgPool) {
    let api = api(pool.clone()).await;
    let id = api.create("Contrato").await;
    let farm = Api {
        router: router(
            pool,
            ports(CompanyKind::Farm),
            api.typesetter.clone(),
            true,
            None,
        ),
        pool: api.pool.clone(),
        typesetter: api.typesetter.clone(),
        company: api.company,
        other_company: api.other_company,
        storage: api.storage.clone(),
    };
    let mut definition = document_definition_json(&ac_71(DataSource::PurchaseContract));
    definition["partner_role"] = json!("seller");
    let save = farm.save(id, definition.clone(), 1).await;
    assert_eq!(save.status, StatusCode::NOT_FOUND, "{:?}", save.body);
    let preview = farm
        .call(
            As::Owner,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": definition })),
        )
        .await;
    assert_eq!(preview.status, StatusCode::NOT_FOUND);
    let mut sale = document_definition_json(&ac_71(DataSource::SaleContract));
    sale["partner_role"] = json!("buyer");
    assert_eq!(farm.save(id, sale, 1).await.status, StatusCode::OK);
}

#[test]
fn the_answer_holds_a_stored_definition_as_it_was() {
    let documents = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/documents");
    let mut paths: Vec<_> = std::fs::read_dir(documents.join("revision_1"))
        .unwrap()
        .map(|entry| entry.unwrap().path().join("definition.json"))
        .collect();
    assert!(!paths.is_empty());
    paths.push(documents.join("ac_71_definition.json"));
    for path in paths {
        let source: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let definition = parse_document_definition(&source).unwrap();
        let at = DateTime::UNIX_EPOCH;
        let by = Uuid::from_u128(5);
        let draft = TemplateVersion::draft(2, definition.clone(), by, at);
        let published = TemplateVersion {
            number: 1,
            layout_revision: Some(1),
            ..draft.clone()
        };
        let answer = serde_json::to_value(TemplateData::new(&TemplateDetails {
            draft_unreadable: false,
            state: TemplateState {
                template: Template::new(
                    Uuid::from_u128(6),
                    TemplateKind::Document,
                    TemplateName::new("Contrato").unwrap(),
                    None,
                    by,
                    at,
                ),
                published: Some(published),
                draft: Some(draft),
                issued_count: 0,
            },
            show_draft: true,
            show_issued_count: true,
        }))
        .unwrap();
        assert_eq!(answer["published"]["definition"], source);
        assert_eq!(answer["draft"]["definition"], source);
    }
}
