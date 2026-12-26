use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use chrono::{TimeZone, Utc};
use serde_json::{Value, json};
use shared_kernel::events::{ActionPerformed, CompanyPurged, EventEnvelope};
use shared_kernel::print_image::ImagePurpose;
use shared_kernel::typeset::Typesetter;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, AssistantReach, Caller, CallerKind, UseCaseError};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{PrintableFormsPorts, router};
use crate::application::definition::json::document_definition_json;
use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::company_logo_source::FoundLogo;
use crate::application::ports::fakes::clock::FakeClock;
use crate::application::ports::fakes::pdf_store::FakePdfStore;
use crate::application::ports::fakes::print_sources::FakePrintSources;
use crate::application::ports::pdf_store::PdfStore;
use crate::application::ports::pdf_store::StoredPdf;
use crate::application::repositories::image_repository::ImageRepository;
use crate::application::usecases::image::testing::{Library, company_logo, printed};
use crate::application::usecases::issue::IssueSources;
use crate::application::usecases::issue::create::{IssueDocumentRequest, IssueDocumentUseCase};
use crate::enterprise::services::fixtures::{
    ac_71, ac_72, agro_boa_safra, company, contract_004, contract_005, designed, joao,
};
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::print_sources::{ContractKind, ContractPrint};
use crate::infra::database::image_repository::PgImageRepository;
use crate::infra::database::issued_form_repository::PgIssuedFormRepository;
use crate::infra::database::template_repository::PgTemplateRepository;
use crate::infra::fonts::TypesetFontCoverage;
use crate::infra::render::document::DocumentRenderer;

const MANAGE: &str = "printable_form_template:manage";
const ISSUE: &str = "printable_form:issue";
const READ: &str = "printable_form:read";
const CONTRACT_READ: &str = "contract:read";
const PARTNER_READ: &str = "partner:read";

const C0: u128 = 0xC0;
const C1: u128 = 0xC1;

struct Directory;

#[async_trait]
impl CompanyDirectory for Directory {
    async fn kind(&self, _company_id: Uuid) -> Result<Option<CompanyKind>, UseCaseError> {
        Ok(Some(CompanyKind::GrainMerchant))
    }
}

#[derive(Debug)]
struct WatchedStore {
    inner: FakePdfStore,
    pool: PgPool,
    rows_seen_at_delete: Mutex<Vec<i64>>,
    failing_delete: Mutex<bool>,
}

#[async_trait]
impl PdfStore for WatchedStore {
    async fn put(&self, key: &str, pdf: Vec<u8>) -> Result<StoredPdf, UseCaseError> {
        self.inner.put(key, pdf).await
    }

    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.inner.get(key).await
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.issued_forms")
            .fetch_one(&self.pool)
            .await
            .unwrap();
        self.rows_seen_at_delete.lock().unwrap().push(rows);
        if *self.failing_delete.lock().unwrap() {
            return Err(shared_kernel::RepositoryError::Unexpected(Box::new(
                std::io::Error::other("storage down"),
            ))
            .into());
        }
        self.inner.delete_prefix(prefix).await
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum As {
    Owner,
    Manager,
    IssuerAll,
    IssuerColleague,
    IssuerContract,
    IssuerPartner,
    IssuerBare,
    Reader,
    Assistant,
    Key,
    OtherOwner,
}

struct World {
    router: Router,
    pool: PgPool,
    typesetter: Typesetter,
    sources: Arc<FakePrintSources>,
    pdfs: Arc<WatchedStore>,
    library: Library,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    bytes: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or(Value::Null)
    }

    fn data(&self) -> Value {
        self.json()["data"].clone()
    }

    fn code(&self) -> String {
        self.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_string()
    }

    fn message(&self) -> String {
        self.json()["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_string()
    }
}

fn granted(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn sale_contract() -> ContractPrint {
    ContractPrint {
        id: Uuid::from_u128(6),
        kind: ContractKind::Sale,
        ..contract_004()
    }
}

async fn world(pool: PgPool) -> Arc<World> {
    world_accepting(pool, true).await
}

async fn world_accepting(pool: PgPool, designed_format: bool) -> Arc<World> {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(&pool).await.unwrap();
    crate::migrate(&pool).await.unwrap();
    let c0 = Uuid::from_u128(C0);
    let c1 = Uuid::from_u128(C1);
    let sources = Arc::new(
        FakePrintSources::default()
            .with_company(c0, company(true))
            .with_company(c1, company(true))
            .with_partner(c0, joao())
            .with_partner(c0, agro_boa_safra())
            .with_contract(c0, contract_004())
            .with_contract(c0, contract_005())
            .with_contract(c0, sale_contract())
            .with_contract(
                c0,
                ContractPrint {
                    id: Uuid::from_u128(7),
                    number: Some("007/2026".to_string()),
                    removed: true,
                    ..contract_004()
                },
            )
            .with_partner(
                c0,
                crate::enterprise::value_objects::print_sources::PartnerPrint {
                    id: Uuid::from_u128(8),
                    name: "Removida Ltda.".to_string(),
                    removed: true,
                    ..joao()
                },
            )
            .with_partner(c1, joao())
            .with_contract(
                c1,
                ContractPrint {
                    id: Uuid::from_u128(0x51),
                    ..contract_004()
                },
            ),
    );
    let pdfs = Arc::new(WatchedStore {
        inner: FakePdfStore::default(),
        pool: pool.clone(),
        rows_seen_at_delete: Mutex::new(Vec::new()),
        failing_delete: Mutex::new(false),
    });
    let typesetter = Typesetter::new(2)
        .unwrap()
        .with_compile_cap(Duration::from_secs(60));
    let library = Library::default();
    let router = router(
        pool.clone(),
        PrintableFormsPorts {
            company_directory: Arc::new(Directory),
            company_logos: library.logos.clone(),
            companies: sources.clone(),
            partners: sources.clone(),
            contracts: sources.clone(),
            contract_picker: sources.clone(),
            pdfs: pdfs.clone(),
            members: Arc::new(
                crate::application::ports::fakes::member_names::FakeMemberNames::default(),
            ),
            file_storage: library.storage.clone(),
        },
        typesetter.clone(),
        designed_format,
        None,
    );
    Arc::new(World {
        router,
        pool,
        typesetter,
        sources,
        pdfs,
        library,
    })
}

impl World {
    async fn call(&self, who: As, method: Method, uri: &str, body: Option<Value>) -> Reply {
        let user = Uuid::from_u128(0xA0);
        let c0 = Uuid::from_u128(C0);
        let regular = |permissions: &[&str]| {
            (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, c0, false, granted(permissions)),
            )
        };
        let (caller, actor) = match who {
            As::Owner => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, c0, true, BTreeSet::new()),
            ),
            As::Manager => regular(&[MANAGE]),
            As::IssuerAll => regular(&[ISSUE, CONTRACT_READ, PARTNER_READ]),
            As::IssuerColleague => (
                Caller::new(None, CallerKind::User(uuid(0xA1))),
                Actor::user(
                    None,
                    uuid(0xA1),
                    c0,
                    false,
                    granted(&[ISSUE, CONTRACT_READ, PARTNER_READ]),
                ),
            ),
            As::IssuerContract => regular(&[ISSUE, CONTRACT_READ]),
            As::IssuerPartner => regular(&[ISSUE, PARTNER_READ]),
            As::IssuerBare => regular(&[ISSUE]),
            As::Reader => regular(&[READ]),
            As::Assistant => {
                let connection = Uuid::now_v7();
                (
                    Caller::new(None, CallerKind::User(user)).with_assistant_connection(connection),
                    Actor::assistant(
                        None,
                        user,
                        c0,
                        true,
                        granted(&[ISSUE, READ, CONTRACT_READ, PARTNER_READ]),
                        AssistantReach::Member,
                        connection,
                    ),
                )
            }
            As::Key => {
                let key = Uuid::now_v7();
                (
                    Caller::new(None, CallerKind::Integration(key)),
                    Actor::integration(
                        None,
                        key,
                        c0,
                        granted(&[ISSUE, READ, CONTRACT_READ, PARTNER_READ]),
                    ),
                )
            }
            As::OtherOwner => (
                Caller::new(None, CallerKind::User(user)),
                Actor::user(None, user, Uuid::from_u128(C1), true, BTreeSet::new()),
            ),
        };
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        request.extensions_mut().insert(caller);
        request.extensions_mut().insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        Reply {
            status,
            headers,
            bytes,
        }
    }

    /// The two images of `fixtures::designed`, with their rows and files.
    async fn add_images(&self) {
        let images = PgImageRepository::new(self.pool.clone());
        for (id, purpose) in [(11, ImagePurpose::Image), (12, ImagePurpose::Logo)] {
            let image = self.library.add(uuid(C0), id, purpose).await;
            let actor = Actor::system(None, uuid(C0));
            let action = ActionPerformed::new(&actor, "test", "template_image", image.id);
            images.add(&image, &action).await.unwrap();
        }
    }

    async fn preview_of(&self, template: Uuid) -> Reply {
        self.call(
            As::IssuerAll,
            Method::POST,
            &format!("/printable-forms/templates/{template}/issue-preview"),
            Some(json!({ "template_version": 1, "record_id": uuid(4), "free_values": {} })),
        )
        .await
    }

    async fn pdf(&self, issued: &Reply) -> Vec<u8> {
        let id = issued.data()["id"].as_str().unwrap().to_string();
        let uri = format!("/printable-forms/issued/{id}/pdf");
        let pdf = self.call(As::Owner, Method::GET, &uri, None).await;
        assert_eq!(pdf.status, StatusCode::OK);
        pdf.bytes
    }

    async fn template(&self, name: &str, definition: Value) -> Uuid {
        let created = self
            .call(
                As::Owner,
                Method::POST,
                "/printable-forms/templates",
                Some(json!({ "name": name, "kind": "document" })),
            )
            .await;
        assert_eq!(created.status, StatusCode::CREATED);
        let id: Uuid = created.data()["id"].as_str().unwrap().parse().unwrap();
        let saved = self
            .call(
                As::Owner,
                Method::PUT,
                &format!("/printable-forms/templates/{id}/draft"),
                Some(json!({ "definition": definition, "row_version": 1 })),
            )
            .await;
        assert_eq!(saved.status, StatusCode::OK, "{:?}", saved.json());
        let row_version = saved.data()["draft"]["row_version"].as_i64().unwrap();
        let published = self
            .call(
                As::Owner,
                Method::POST,
                &format!("/printable-forms/templates/{id}/publish"),
                Some(json!({ "row_version": row_version })),
            )
            .await;
        assert_eq!(published.status, StatusCode::OK, "{:?}", published.json());
        id
    }

    async fn issue(
        &self,
        who: As,
        template: Uuid,
        record: Option<Uuid>,
        free_values: Value,
    ) -> Reply {
        self.issue_with(who, Uuid::now_v7(), template, record, free_values)
            .await
    }

    async fn issue_with(
        &self,
        who: As,
        request_id: Uuid,
        template: Uuid,
        record: Option<Uuid>,
        free_values: Value,
    ) -> Reply {
        self.call(
            who,
            Method::POST,
            "/printable-forms/issued",
            Some(json!({
                "request_id": request_id, "template_id": template, "template_version": 1,
                "record_id": record, "free_values": free_values
            })),
        )
        .await
    }

    async fn counter(&self, template: Uuid) -> Option<i64> {
        sqlx::query_scalar(
            "SELECT last_number FROM printable_forms.form_counters WHERE template_id = $1",
        )
        .bind(template)
        .fetch_optional(&self.pool)
        .await
        .unwrap()
    }

    async fn rows(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM printable_forms.issued_forms")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn contract_definition() -> Value {
    let mut definition = document_definition_json(&ac_71(DataSource::PurchaseContract));
    definition["partner_role"] = json!("seller");
    definition
}

fn designed_contract() -> Value {
    let mut definition =
        document_definition_json(&ac_71(DataSource::PurchaseContract).into_designed());
    definition["partner_role"] = json!("seller");
    definition["style"]["font"] = json!("dejavu_sans");
    definition["header"] = json!({
        "logo": { "source": "none" }, "title": "Contrato de compra", "subtitle": null
    });
    definition["footer"] = json!({ "company": ["name", "document"], "text": null });
    definition["body"].as_array_mut().unwrap().push(json!({
        "type": "table", "look": "grid", "header_row": false,
        "columns": [
            { "width": 1, "align": "left" }, { "width": 1, "align": "left" },
            { "width": 1, "align": "left" }
        ],
        "rows": [ [
            { "content": [ { "type": "text", "text": "Vendedor" } ] },
            { "content": [ { "type": "variable", "key": "partner.name" } ] },
            { "content": [ { "type": "variable", "key": "partner.document" } ] }
        ] ]
    }));
    definition
}

fn name_only_definition() -> Value {
    json!({
        "format": 1, "kind": "document", "data_source": "purchase_contract",
        "partner_role": "seller", "free_fields": [],
        "body": [ { "type": "paragraph", "align": "left", "content": [
            { "type": "text", "text": "Contrato " },
            { "type": "variable", "key": "contract.number" },
            { "type": "text", "text": " com " },
            { "type": "variable", "key": "partner.name" } ] } ],
        "signatures": null
    })
}

fn ficha_definition() -> Value {
    document_definition_json(&ac_72())
}

fn ficha_values() -> Value {
    json!({
        "f_produtox": "Soja", "f_qtdsacas": "350.5", "f_precosca": 11850,
        "f_dataentr": "2026-12-22", "f_formapag": "À vista"
    })
}

fn long_text_definition(chips: usize) -> Value {
    let body: Vec<Value> = (0..chips)
        .map(|_| {
            json!({ "type": "paragraph", "align": "justify", "content": [
                { "type": "free_field", "id": "f_longotxt" } ] })
        })
        .collect();
    json!({
        "format": 1, "kind": "document", "data_source": "none", "partner_role": null,
        "free_fields": [ { "id": "f_longotxt", "label": "Texto", "type": "long_text",
                           "max_chars": 1000, "required": false } ],
        "body": body, "signatures": null
    })
}

fn words(characters: usize) -> String {
    "colheita armazenagem contrato produtor safra "
        .chars()
        .cycle()
        .take(characters)
        .collect()
}

fn uuid(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

#[sqlx::test(migrations = false)]
async fn m25_refuses_with_the_partner_text_before_any_record_is_read(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Contrato", contract_definition()).await;
    let uri = format!("/printable-forms/templates/{template}");
    let preview_body = json!({ "template_version": 1, "record_id": uuid(4), "free_values": {} });

    for who in [As::IssuerContract, As::IssuerBare] {
        let issue = world.issue(who, template, Some(uuid(4)), json!({})).await;
        assert_eq!(issue.status, StatusCode::FORBIDDEN, "{who:?}");
        let preview = world
            .call(
                who,
                Method::POST,
                &format!("{uri}/issue-preview"),
                Some(preview_body.clone()),
            )
            .await;
        assert_eq!(preview.status, StatusCode::FORBIDDEN, "{who:?}");
        let picker = world
            .call(who, Method::GET, &format!("{uri}/contracts"), None)
            .await;
        assert_eq!(picker.status, StatusCode::FORBIDDEN, "{who:?}");
        for reply in [&issue, &preview, &picker] {
            assert_eq!(reply.code(), "forbidden");
            assert_eq!(
                reply.message(),
                "Você não tem permissão para ver parceiros.",
                "{who:?}"
            );
        }
    }
    assert_eq!(world.sources.record_reads(), 0, "no record was read");
    assert_eq!(world.rows().await, 0);
    assert_eq!(world.counter(template).await, None);

    let contract_only = world.template("So o nome", name_only_definition()).await;
    let allowed = world
        .issue(As::IssuerContract, contract_only, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(allowed.status, StatusCode::CREATED, "{:?}", allowed.json());
    let without_contract = world
        .issue(As::IssuerPartner, contract_only, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(without_contract.status, StatusCode::FORBIDDEN);
    assert_eq!(
        without_contract.message(),
        "Você não tem permissão para ver contratos."
    );
    let ok = world
        .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(ok.status, StatusCode::CREATED, "{:?}", ok.json());
    let owner = world
        .issue(As::Owner, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(owner.status, StatusCode::CREATED, "an owner passes");
}

#[sqlx::test(migrations = false)]
async fn the_company_wide_issued_count_is_null_for_who_only_issues(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("So o nome", name_only_definition()).await;
    let issued = world
        .issue(As::Owner, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(issued.status, StatusCode::CREATED, "{:?}", issued.json());
    for (who, expected) in [
        (As::Manager, json!(1)),
        (As::Reader, json!(1)),
        (As::IssuerAll, Value::Null),
    ] {
        let listed = world
            .call(who, Method::GET, "/printable-forms/templates", None)
            .await;
        assert_eq!(listed.status, StatusCode::OK);
        assert_eq!(listed.data()[0].get("issued_count"), Some(&expected));
        let got = world
            .call(
                who,
                Method::GET,
                &format!("/printable-forms/templates/{template}"),
                None,
            )
            .await;
        assert_eq!(got.status, StatusCode::OK);
        assert_eq!(got.data().get("issued_count"), Some(&expected));
    }
}

#[sqlx::test(migrations = false)]
async fn a_partner_template_needs_partner_read_and_issue_refuses_assistants_keys_and_readers(
    pool: PgPool,
) {
    let world = world(pool).await;
    let template = world.template("Ficha", ficha_definition()).await;
    for who in [As::IssuerBare, As::IssuerContract] {
        let reply = world
            .issue(who, template, Some(uuid(1)), ficha_values())
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{who:?}");
        assert_eq!(
            reply.message(),
            "Você não tem permissão para ver parceiros."
        );
    }
    for who in [As::Assistant, As::Key, As::Reader, As::Manager] {
        let reply = world
            .issue(who, template, Some(uuid(1)), ficha_values())
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{who:?}");
    }
    assert_eq!(world.sources.record_reads(), 0);
}

#[sqlx::test(migrations = false)]
async fn another_companys_contract_is_404_a_removed_one_is_record_unavailable(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Contrato", contract_definition()).await;
    for (record, label) in [
        (uuid(0x51), "another company's contract"),
        (uuid(0x999), "an id that never existed"),
        (uuid(6), "a sale contract on a purchase template"),
    ] {
        let reply = world
            .issue(As::IssuerAll, template, Some(record), json!({}))
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{label}");
        assert_eq!(reply.code(), "not_found", "{label}");
    }
    let removed = world
        .issue(As::IssuerAll, template, Some(uuid(7)), json!({}))
        .await;
    assert_eq!(removed.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(removed.code(), "record_unavailable");
    assert_eq!(
        removed.message(),
        "Este contrato não está mais disponível. Escolha outro."
    );
    let missing = world.issue(As::IssuerAll, template, None, json!({})).await;
    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing.json()["error"]["details"][0]["path"], "record_id");
    assert_eq!(
        missing.json()["error"]["details"][0]["message"],
        "Escolha o contrato."
    );

    let ficha = world.template("Ficha", ficha_definition()).await;
    let removed_partner = world
        .issue(As::IssuerAll, ficha, Some(uuid(8)), ficha_values())
        .await;
    assert_eq!(removed_partner.code(), "record_unavailable");
    assert_eq!(
        removed_partner.message(),
        "Este parceiro não está mais disponível. Escolha outro."
    );
    let foreign_partner = world
        .issue(As::IssuerAll, ficha, Some(uuid(0x777)), ficha_values())
        .await;
    assert_eq!(foreign_partner.status, StatusCode::NOT_FOUND);
    assert_eq!(world.counter(template).await, None, "no number was taken");
    assert_eq!(world.counter(ficha).await, None);
    assert_eq!(world.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_repeated_request_id_answers_the_first_document_and_takes_no_number(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Contrato", contract_definition()).await;
    let request = Uuid::now_v7();
    let first = world
        .issue_with(As::IssuerAll, request, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(first.status, StatusCode::CREATED);
    let again = world
        .issue_with(As::IssuerAll, request, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.data()["id"], first.data()["id"]);
    assert_eq!(again.data()["number"], 1);
    let different = world
        .issue_with(As::IssuerAll, request, template, Some(uuid(5)), json!({}))
        .await;
    assert_eq!(different.status, StatusCode::OK);
    assert_eq!(different.data()["id"], first.data()["id"]);
    assert_eq!(world.rows().await, 1);
    assert_eq!(world.counter(template).await, Some(1));
    assert_eq!(world.pdfs.inner.keys().len(), 1);

    let double_click = {
        let id = Uuid::now_v7();
        let (left, right) = tokio::join!(
            world.issue_with(As::IssuerAll, id, template, Some(uuid(4)), json!({})),
            world.issue_with(As::IssuerAll, id, template, Some(uuid(4)), json!({})),
        );
        (left, right)
    };
    assert_eq!(double_click.0.data()["id"], double_click.1.data()["id"]);
    assert_eq!(world.rows().await, 2);
    assert_eq!(world.counter(template).await, Some(2));
}

#[sqlx::test(migrations = false)]
async fn concurrent_issues_take_consecutive_numbers_without_gaps_or_repeats(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Contrato", contract_definition()).await;
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let world = world.clone();
        tasks.push(tokio::spawn(async move {
            world
                .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
                .await
        }));
    }
    let mut numbers = BTreeSet::new();
    for task in tasks {
        let reply = task.await.unwrap();
        assert_eq!(reply.status, StatusCode::CREATED, "{:?}", reply.json());
        numbers.insert(reply.data()["number"].as_i64().unwrap());
    }
    assert_eq!(numbers, BTreeSet::from([1, 2, 3, 4]));
    assert_eq!(world.counter(template).await, Some(4));
    assert_eq!(world.pdfs.inner.keys().len(), 4);
}

#[sqlx::test(migrations = false)]
async fn failures_before_the_commit_take_no_number_and_leave_no_row(pool: PgPool) {
    let world = world(pool).await;
    let ficha = world.template("Ficha", ficha_definition()).await;
    let first = world
        .issue(As::IssuerAll, ficha, Some(uuid(1)), ficha_values())
        .await;
    assert_eq!(first.data()["number"], 1);

    let missing_required = world
        .issue(
            As::IssuerAll,
            ficha,
            Some(uuid(1)),
            json!({ "f_precosca": 100 }),
        )
        .await;
    assert_eq!(missing_required.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing_required.message(), "Corrija os campos marcados.");
    let paths: BTreeSet<String> = missing_required.json()["error"]["details"]
        .as_array()
        .unwrap()
        .iter()
        .map(|detail| detail["path"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        paths,
        BTreeSet::from([
            "free_values.f_produtox".to_string(),
            "free_values.f_qtdsacas".to_string()
        ])
    );
    let unknown = world
        .issue(
            As::IssuerAll,
            ficha,
            Some(uuid(1)),
            json!({ "f_produtox": "x", "f_qtdsacas": "1", "f_naoexiste": "y" }),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);

    *world.pdfs.inner.failing.lock().unwrap() = true;
    let store_down = world
        .issue(As::IssuerAll, ficha, Some(uuid(1)), ficha_values())
        .await;
    assert_eq!(store_down.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(store_down.code(), "render_busy");
    assert_eq!(
        world.counter(ficha).await,
        Some(1),
        "a store failure rolls back"
    );
    assert_eq!(world.rows().await, 1);
    *world.pdfs.inner.failing.lock().unwrap() = false;

    let held = world
        .typesetter
        .permit(uuid(C0), Duration::from_secs(5))
        .await
        .unwrap();
    let started = Instant::now();
    let busy = world
        .issue(As::IssuerAll, ficha, Some(uuid(1)), ficha_values())
        .await;
    assert!(
        started.elapsed() >= Duration::from_secs(10),
        "an issue waits 10 s"
    );
    assert_eq!(busy.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(busy.code(), "render_busy");
    drop(held);
    assert_eq!(
        world.counter(ficha).await,
        Some(1),
        "a busy engine takes no number"
    );

    let next = world
        .issue(As::IssuerAll, ficha, Some(uuid(1)), ficha_values())
        .await;
    assert_eq!(next.status, StatusCode::CREATED);
    assert_eq!(next.data()["number"], 2, "no gap after four failures");
    assert_eq!(world.pdfs.inner.keys().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_document_over_ten_pages_is_422_document_too_long_and_takes_no_number(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Longo", long_text_definition(40)).await;
    let ok_value = json!({ "f_longotxt": words(30) });
    let first = world
        .issue(As::IssuerBare, template, None, ok_value.clone())
        .await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.json());
    assert_eq!(first.data()["page_count"], 1);

    let long = json!({ "f_longotxt": words(1000) });
    let eleven = world
        .issue(As::IssuerBare, template, None, long.clone())
        .await;
    assert_eq!(
        eleven.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        eleven.json()
    );
    assert_eq!(eleven.code(), "document_too_long");
    assert_eq!(
        eleven.message(),
        "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo."
    );
    assert!(eleven.json()["error"]["page_count"].as_u64().unwrap() > 10);
    assert_eq!(
        world.counter(template).await,
        Some(1),
        "no number was taken"
    );
    assert_eq!(world.rows().await, 1);
    assert_eq!(world.pdfs.inner.keys().len(), 1, "no PDF was stored");

    let preview = world
        .call(
            As::IssuerBare,
            Method::POST,
            &format!("/printable-forms/templates/{template}/issue-preview"),
            Some(json!({ "template_version": 1, "free_values": long })),
        )
        .await;
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.json());
    assert_eq!(preview.data()["too_long"], true);
    assert!(preview.data()["page_count"].as_u64().unwrap() > 10);
    assert_eq!(preview.data()["pages"].as_array().unwrap().len(), 10);

    let budget = world.template("Enorme", long_text_definition(70)).await;
    let refused = world.issue(As::IssuerBare, budget, None, long).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.code(), "document_too_long");
    assert!(
        refused.json()["error"].get("page_count").is_none(),
        "the render budget refused before any count"
    );
    assert_eq!(world.counter(budget).await, None);
}

#[sqlx::test(migrations = false)]
async fn the_issue_preview_lists_what_is_missing_and_what_is_invalid_without_taking_a_number(
    pool: PgPool,
) {
    let world = world(pool).await;
    let ficha = world.template("Ficha", ficha_definition()).await;
    let uri = format!("/printable-forms/templates/{ficha}/issue-preview");
    let preview = world
        .call(
            As::IssuerAll,
            Method::POST,
            &uri,
            Some(json!({ "template_version": 1, "record_id": uuid(2), "free_values": { "f_precosca": 100 } })),
        )
        .await;
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.json());
    let data = preview.data();
    assert_eq!(data["template_version"], 1);
    assert_eq!(data["record_label"], "Agro Boa Safra Ltda.");
    assert_eq!(data["too_long"], false);
    assert_eq!(data["page_count"], 1);
    let invalid: Vec<&str> = data["invalid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|detail| detail["message"].as_str().unwrap())
        .collect();
    assert!(invalid.contains(&"Preencha Produto."), "{invalid:?}");
    assert!(
        invalid.contains(&"Preencha Quantidade (sacas)."),
        "{invalid:?}"
    );
    assert!(!data["missing"].as_array().unwrap().is_empty());
    assert_eq!(world.counter(ficha).await, None);
    assert_eq!(world.rows().await, 0);

    let stale = world
        .call(
            As::IssuerAll,
            Method::POST,
            &uri,
            Some(json!({ "template_version": 2, "record_id": uuid(1), "free_values": {} })),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.code(), "template_version_changed");
    assert_eq!(
        stale.message(),
        "O modelo foi atualizado. Confira a prévia e emita de novo."
    );
}

#[sqlx::test(migrations = false)]
async fn a_designed_template_is_previewed_published_and_issued_with_its_layout(pool: PgPool) {
    let world = world(pool.clone()).await;
    let definition = designed_contract();
    let drafted = world
        .call(
            As::Owner,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": definition })),
        )
        .await;
    assert_eq!(drafted.status, StatusCode::OK, "{:?}", drafted.json());
    assert_eq!(drafted.data()["details"], json!([]));
    assert_eq!(drafted.data()["page_starts"][0], "body.0");
    let table = definition["body"].as_array().unwrap().len() - 1;
    assert_eq!(
        drafted.data()["warnings"][0]["path"],
        format!("body.{table}.rows.0.2.content.0")
    );

    let template = world.template("Contrato", definition).await;
    let revision: Option<i32> =
        sqlx::query_scalar("SELECT layout_revision FROM printable_forms.template_versions")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(revision, Some(2));

    let preview = world
        .call(
            As::IssuerAll,
            Method::POST,
            &format!("/printable-forms/templates/{template}/issue-preview"),
            Some(json!({ "template_version": 1, "record_id": uuid(4), "free_values": {} })),
        )
        .await;
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.json());
    let data = preview.data();
    let pages = data["pages"].as_array().unwrap().len();
    assert_eq!(data["page_starts"].as_array().unwrap().len(), pages);
    assert_eq!(data["page_starts"][0], "body.0");

    let issued = world
        .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(issued.status, StatusCode::CREATED, "{:?}", issued.json());
    assert_eq!(issued.data()["page_count"], json!(pages));
}

#[sqlx::test(migrations = false)]
async fn without_the_designed_format_only_the_builder_preview_takes_it(pool: PgPool) {
    let accepting = world(pool.clone()).await;
    let template = accepting.template("Contrato", designed_contract()).await;
    let copied = accepting
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{template}/copy"),
            None,
        )
        .await;
    let draft = copied.data()["id"].as_str().unwrap().to_string();
    let world = world_accepting(pool, false).await;

    let limits = world
        .call(As::Owner, Method::GET, "/printable-forms/limits", None)
        .await;
    assert_eq!(limits.data()["designed_format"], false);
    assert_eq!(
        limits.data()["designed"],
        json!({
            "images": 10,
            "image_width_mm": { "min": 10, "max": 160 },
            "table_columns": 6,
            "table_rows": 60,
            "table_cells": 200,
            "document_cells": 400,
        })
    );
    let drafted = world
        .call(
            As::Owner,
            Method::POST,
            "/printable-forms/templates/document-preview",
            Some(json!({ "definition": designed_contract() })),
        )
        .await;
    assert_eq!(drafted.status, StatusCode::OK, "{:?}", drafted.json());

    let first = world.template("Outro", contract_definition()).await;
    let uri = format!("/printable-forms/templates/{first}/draft");
    let started = world.call(As::Owner, Method::POST, &uri, None).await;
    assert!(started.status.is_success());
    let row_version = started.data()["draft"]["row_version"].clone();
    let saved = world
        .call(
            As::Owner,
            Method::PUT,
            &uri,
            Some(json!({ "definition": designed_contract(), "row_version": row_version })),
        )
        .await;
    assert_eq!(saved.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(saved.code(), "invalid");

    for (method, uri, body) in [
        (
            Method::POST,
            format!("/printable-forms/templates/{template}/issue-preview"),
            Some(json!({ "template_version": 1, "record_id": uuid(4), "free_values": {} })),
        ),
        (
            Method::POST,
            format!("/printable-forms/templates/{template}/draft"),
            None,
        ),
        (
            Method::GET,
            format!("/printable-forms/templates/{template}"),
            None,
        ),
        (
            Method::GET,
            format!("/printable-forms/templates/{template}/versions/1"),
            None,
        ),
        (
            Method::GET,
            format!("/printable-forms/templates/{draft}"),
            None,
        ),
        (
            Method::POST,
            format!("/printable-forms/templates/{template}/copy"),
            None,
        ),
        (
            Method::POST,
            format!("/printable-forms/templates/{draft}/copy"),
            None,
        ),
        (
            Method::GET,
            format!("/printable-forms/templates/{template}/contracts"),
            None,
        ),
    ] {
        let reply = world.call(As::Owner, method, &uri, body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
        assert_eq!(reply.code(), "template_newer_format", "{uri}");
        assert_eq!(
            reply.json()["error"]["message"],
            "Este modelo foi feito em uma versão mais nova do sistema."
        );
    }
    let refused = world
        .issue(As::Owner, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.code(), "template_newer_format");
    assert_eq!(world.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn an_archived_template_is_422_template_archived_on_preview_picker_and_issue(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Contrato", contract_definition()).await;
    let archived = world
        .call(
            As::Owner,
            Method::POST,
            &format!("/printable-forms/templates/{template}/archive"),
            None,
        )
        .await;
    assert_eq!(archived.status, StatusCode::OK);
    let issue = world
        .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
        .await;
    let preview = world
        .call(
            As::IssuerAll,
            Method::POST,
            &format!("/printable-forms/templates/{template}/issue-preview"),
            Some(json!({ "template_version": 1, "record_id": uuid(4), "free_values": {} })),
        )
        .await;
    let picker = world
        .call(
            As::IssuerAll,
            Method::GET,
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;
    for reply in [issue, preview, picker] {
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "template_archived");
        assert_eq!(
            reply.message(),
            "Este modelo está arquivado. Reative-o para emitir."
        );
    }
    assert_eq!(world.counter(template).await, None);
}

#[sqlx::test(migrations = false)]
async fn the_contract_picker_lists_this_companys_contracts_of_the_templates_kind(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Contrato", contract_definition()).await;
    let picker = world
        .call(
            As::IssuerAll,
            Method::GET,
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;
    assert_eq!(picker.status, StatusCode::OK, "{:?}", picker.json());
    let body = picker.json();
    let ids: Vec<String> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        ids.len(),
        2,
        "004 and 005: not the sale, the removed or another company's"
    );
    assert!(ids.contains(&uuid(4).to_string()));
    assert!(ids.contains(&uuid(5).to_string()));
    let item = &body["data"][0];
    assert!(item["quantity_text"].as_str().unwrap().ends_with(" sc"));
    assert_eq!(body["meta"]["total"], 2);
    let ficha = world.template("Ficha", ficha_definition()).await;
    let not_contract = world
        .call(
            As::IssuerAll,
            Method::GET,
            &format!("/printable-forms/templates/{ficha}/contracts"),
            None,
        )
        .await;
    assert!(
        not_contract.status.is_client_error(),
        "{:?}",
        not_contract.json()
    );
    let foreign = world
        .call(
            As::OtherOwner,
            Method::GET,
            &format!("/printable-forms/templates/{template}/contracts"),
            None,
        )
        .await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn ac_71_end_to_end_the_contract_is_issued_listed_read_and_downloaded(pool: PgPool) {
    let world = world(pool).await;
    let template = world
        .template("Contrato compra", contract_definition())
        .await;
    let issued = world
        .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(issued.status, StatusCode::CREATED, "{:?}", issued.json());
    let data = issued.data();
    assert_eq!(data["number"], 1);
    assert_eq!(data["number_text"], "Nº 0001");
    assert_eq!(data["kind"], "document");
    assert_eq!(data["data_source"], "purchase_contract");
    assert_eq!(data["record_id"], uuid(4).to_string());
    assert_eq!(data["record_label"], "Contrato 004/2026 · João da Silva");
    assert_eq!(data["template_name"], "Contrato compra");
    assert_eq!(data["page_count"], 1);
    let values = &data["document_values"];
    assert_eq!(
        values["variables"]["partner.document"]["text"],
        "529.982.247-25"
    );
    assert_eq!(
        values["variables"]["contract.total_words"]["text"],
        "cento e vinte mil reais"
    );
    assert_eq!(values["record"]["source"], "purchase_contract");
    let id = data["id"].as_str().unwrap().to_string();

    let pdf = world
        .call(
            As::Reader,
            Method::GET,
            &format!("/printable-forms/issued/{id}/pdf"),
            None,
        )
        .await;
    assert_eq!(pdf.status, StatusCode::OK);
    assert!(pdf.bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf.headers["content-type"], "application/pdf");
    assert_eq!(
        pdf.headers["content-disposition"],
        "attachment; filename=\"contrato-compra-0001.pdf\"; filename*=UTF-8''Contrato%20compra-0001.pdf"
    );
    assert_eq!(pdf.headers["content-security-policy"], "sandbox");
    assert_eq!(pdf.headers["cache-control"], "no-store");
    let stored = world
        .pdfs
        .inner
        .objects
        .lock()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .clone();
    assert_eq!(pdf.bytes, stored, "the stored bytes, never re-rendered");
    let again = world
        .call(
            As::Reader,
            Method::GET,
            &format!("/printable-forms/issued/{id}/pdf"),
            None,
        )
        .await;
    assert_eq!(again.bytes, pdf.bytes);
    assert!(
        String::from_utf8_lossy(&pdf.bytes).contains("D:"),
        "dates in the PDF"
    );

    let get = world
        .call(
            As::Reader,
            Method::GET,
            &format!("/printable-forms/issued/{id}"),
            None,
        )
        .await;
    assert_eq!(get.status, StatusCode::OK);
    assert_eq!(get.data()["document_values"], data["document_values"]);
    let list = world
        .call(As::Reader, Method::GET, "/printable-forms/issued", None)
        .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json()["meta"]["total"], 1);
    assert!(list.json()["data"][0].get("document_values").is_none());
    assert_eq!(
        list.json()["data"][0]["record_label"],
        "Contrato 004/2026 · João da Silva"
    );

    for uri in [
        "/printable-forms/issued".to_string(),
        format!("/printable-forms/issued/{id}"),
        format!("/printable-forms/issued/{id}/pdf"),
    ] {
        let reply = world.call(As::IssuerAll, Method::GET, &uri, None).await;
        assert_eq!(
            reply.status,
            StatusCode::OK,
            "the issuer reads their own: {uri}"
        );
        let colleague = world
            .call(As::IssuerColleague, Method::GET, &uri, None)
            .await;
        if uri.ends_with("issued") {
            assert_eq!(colleague.status, StatusCode::OK);
            assert_eq!(colleague.json()["meta"]["total"], 0, "only their own rows");
        } else {
            assert_eq!(
                colleague.status,
                StatusCode::NOT_FOUND,
                "a colleague's: {uri}"
            );
        }
    }
    for who in [As::Manager, As::Assistant, As::Key] {
        for uri in [
            "/printable-forms/issued".to_string(),
            format!("/printable-forms/issued/{id}"),
            format!("/printable-forms/issued/{id}/pdf"),
        ] {
            let reply = world.call(who, Method::GET, &uri, None).await;
            assert_eq!(reply.status, StatusCode::FORBIDDEN, "{who:?} {uri}");
        }
    }
    for uri in [
        "/printable-forms/issued".to_string(),
        format!("/printable-forms/issued/{id}"),
        format!("/printable-forms/issued/{id}/pdf"),
    ] {
        let other = world.call(As::OtherOwner, Method::GET, &uri, None).await;
        if uri.ends_with("issued") {
            assert_eq!(other.json()["meta"]["total"], 0);
        } else {
            assert_eq!(other.status, StatusCode::NOT_FOUND, "{uri}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn ac_72_end_to_end_the_ficha_de_compra_prints_the_free_fields(pool: PgPool) {
    let world = world(pool).await;
    let ficha = world.template("Ficha de Compra", ficha_definition()).await;
    let issued = world
        .issue(As::IssuerPartner, ficha, Some(uuid(1)), ficha_values())
        .await;
    assert_eq!(issued.status, StatusCode::CREATED, "{:?}", issued.json());
    let values = issued.data()["document_values"].clone();
    assert_eq!(values["free_fields"]["f_qtdsacas"]["text"], "350,5");
    assert_eq!(values["free_fields"]["f_precosca"]["text"], "R$ 118,50");
    assert_eq!(values["free_fields"]["f_dataentr"]["text"], "22/12/2026");
    assert_eq!(values["free_fields"]["f_produtox"]["text"], "Soja");
    assert_eq!(values["free_fields"]["f_observac"]["value"], Value::Null);
    assert_eq!(values["variables"]["partner.name"]["group"], "Produtor");
    assert_eq!(values["variables"]["document.number"]["text"], "Nº 0001");
    assert_eq!(issued.data()["record_label"], "João da Silva");
    assert_eq!(issued.data()["number_text"], "Nº 0001");
    let pdf = world
        .call(
            As::Reader,
            Method::GET,
            &format!(
                "/printable-forms/issued/{}/pdf",
                issued.data()["id"].as_str().unwrap()
            ),
            None,
        )
        .await;
    assert_eq!(
        pdf.headers["content-disposition"],
        "attachment; filename=\"ficha-de-compra-0001.pdf\"; filename*=UTF-8''Ficha%20de%20Compra-0001.pdf"
    );
}

#[sqlx::test(migrations = false)]
async fn the_file_name_drops_quotes_slashes_and_accents_and_keeps_the_name_at_issue(pool: PgPool) {
    let world = world(pool).await;
    let template = world
        .template("Contrato \"Safra\" ../ Ação", name_only_definition())
        .await;
    let issued = world
        .issue(As::IssuerContract, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(issued.status, StatusCode::CREATED);
    let uri = format!(
        "/printable-forms/issued/{}/pdf",
        issued.data()["id"].as_str().unwrap()
    );
    let renamed = world
        .call(
            As::Owner,
            Method::PATCH,
            &format!("/printable-forms/templates/{template}"),
            Some(json!({ "name": "Outro nome" })),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK);
    let pdf = world.call(As::Reader, Method::GET, &uri, None).await;
    let disposition = pdf.headers["content-disposition"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        disposition.starts_with(
            "attachment; filename=\"contrato-safra-acao-0001.pdf\"; filename*=UTF-8''"
        ),
        "{disposition}"
    );
    assert_eq!(disposition.matches('"').count(), 2, "{disposition}");
    assert!(!disposition.contains('/'), "{disposition}");
    assert!(
        !disposition.contains("Outro"),
        "the name at issue, not the current one"
    );
    assert!(disposition.is_ascii());
}

#[sqlx::test(migrations = false)]
async fn the_file_name_is_ascii_only(pool: PgPool) {
    let world = world(pool).await;
    let template = world
        .template("Contrato 日本 ß", name_only_definition())
        .await;
    let issued = world
        .issue(As::IssuerContract, template, Some(uuid(4)), json!({}))
        .await;
    let uri = format!(
        "/printable-forms/issued/{}/pdf",
        issued.data()["id"].as_str().unwrap()
    );
    let pdf = world.call(As::Reader, Method::GET, &uri, None).await;
    let disposition = pdf.headers["content-disposition"].as_bytes().to_vec();
    assert!(
        disposition.is_ascii(),
        "{}",
        String::from_utf8_lossy(&disposition)
    );
}

#[sqlx::test(migrations = false)]
async fn the_issued_list_searches_the_minimal_search_text_and_never_the_address_or_phone(
    pool: PgPool,
) {
    let world = world(pool).await;
    let contract = world.template("Contrato", contract_definition()).await;
    let name_only = world.template("So o nome", name_only_definition()).await;
    let ficha = world.template("Ficha", ficha_definition()).await;
    for (template, record, values) in [
        (contract, uuid(4), json!({})),
        (name_only, uuid(5), json!({})),
        (ficha, uuid(1), ficha_values()),
    ] {
        let issued = world
            .issue(As::IssuerAll, template, Some(record), values)
            .await;
        assert_eq!(issued.status, StatusCode::CREATED, "{:?}", issued.json());
    }
    let search = |term: &'static str| {
        let world = world.clone();
        async move {
            let reply = world
                .call(
                    As::Reader,
                    Method::GET,
                    &format!("/printable-forms/issued?search={term}"),
                    None,
                )
                .await;
            assert_eq!(reply.status, StatusCode::OK, "{term}");
            reply.json()["meta"]["total"].as_i64().unwrap()
        }
    };
    assert_eq!(
        search("silva").await,
        2,
        "João da Silva on the contract and the ficha"
    );
    assert_eq!(
        search("agro").await,
        1,
        "contract 005's partner on the name-only one"
    );
    assert_eq!(
        search("52998224725").await,
        2,
        "the document, where the version prints it"
    );
    assert_eq!(
        search("11222333000181").await,
        0,
        "a document the version does not print"
    );
    assert_eq!(search("004").await, 1, "the contract number");
    assert_eq!(search("005").await, 1);
    assert_eq!(search("soja").await, 1, "a free-field text");
    assert_eq!(search("350").await, 1);
    for private in ["palmeiras", "987654321", "99999", "centro", "75901"] {
        assert_eq!(search(private).await, 0, "{private} is never searched");
    }
    let number = world
        .call(
            As::Reader,
            Method::GET,
            "/printable-forms/issued?number=1",
            None,
        )
        .await;
    assert_eq!(
        number.json()["meta"]["total"],
        3,
        "number 1 of each template"
    );
    let by_template = world
        .call(
            As::Reader,
            Method::GET,
            &format!("/printable-forms/issued?template_id={ficha}&kind=document"),
            None,
        )
        .await;
    assert_eq!(by_template.json()["meta"]["total"], 1);
    let paged = world
        .call(
            As::Reader,
            Method::GET,
            "/printable-forms/issued?per_page=2&page=2",
            None,
        )
        .await;
    assert_eq!(paged.json()["data"].as_array().unwrap().len(), 1);
    assert_eq!(paged.json()["meta"]["total"], 3);
}

#[sqlx::test(migrations = false)]
async fn the_name_only_template_keeps_the_partner_document_out_of_the_search_text(pool: PgPool) {
    let world = world(pool).await;
    let name_only = world.template("So o nome", name_only_definition()).await;
    world
        .issue(As::IssuerContract, name_only, Some(uuid(4)), json!({}))
        .await;
    let stored: String = sqlx::query_scalar("SELECT search_text FROM printable_forms.issued_forms")
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert!(stored.contains("joao da silva"), "{stored}");
    for private in ["52998224725", "palmeiras", "987654321", "64999991234"] {
        assert!(!stored.contains(private), "{private} in {stored}");
    }
    let snapshot: Value =
        sqlx::query_scalar("SELECT field_values FROM printable_forms.issued_forms")
            .fetch_one(&world.pool)
            .await
            .unwrap();
    let used: BTreeSet<&str> = snapshot["variables"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(used, BTreeSet::from(["contract.number", "partner.name"]));
}

#[sqlx::test(migrations = false)]
async fn today_and_the_number_are_taken_after_the_counter_across_midnight(pool: PgPool) {
    let world = world(pool.clone()).await;
    let template = world.template("Contrato", name_only_with_today()).await;
    let templates = Arc::new(PgTemplateRepository::new(pool.clone(), true));
    let sources = IssueSources {
        templates,
        companies: world.sources.clone(),
        partners: world.sources.clone(),
        contracts: world.sources.clone(),
        fonts: Arc::new(TypesetFontCoverage),
        images: world.library.document_images(),
    };
    let late = Utc.with_ymd_and_hms(2026, 12, 22, 2, 59, 59).unwrap();
    let after_midnight = Utc.with_ymd_and_hms(2026, 12, 22, 3, 0, 1).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FakeClock::sequence(vec![late, after_midnight]));
    let usecase = IssueDocumentUseCase::new(
        sources,
        Arc::new(PgIssuedFormRepository::new(pool)),
        Arc::new(DocumentRenderer::new(world.typesetter.clone())),
        world.pdfs.clone(),
        clock,
        Arc::new(crate::application::ports::fakes::member_names::FakeMemberNames::default()),
    );
    let actor = Actor::user(
        None,
        uuid(0xA0),
        uuid(C0),
        false,
        granted(&[ISSUE, CONTRACT_READ]),
    );
    let issued = usecase
        .handle(
            &actor,
            IssueDocumentRequest {
                request_id: Uuid::now_v7(),
                template_id: template,
                template_version: 1,
                record_id: Some(uuid(4)),
                free_values: json!({}),
            },
        )
        .await
        .unwrap()
        .data;
    assert_eq!(issued.issued_at, after_midnight);
    assert_eq!(issued.field_values["today"], "2026-12-22");
    assert_eq!(
        issued.field_values["variables"]["date.today"]["text"],
        "22/12/2026"
    );
    assert_eq!(
        issued.field_values["variables"]["date.today_words"]["text"],
        "22 de dezembro de 2026"
    );
    assert_eq!(
        issued.field_values["variables"]["document.number"]["text"],
        "Nº 0001"
    );
    let bytes = world
        .pdfs
        .inner
        .objects
        .lock()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .clone();
    assert!(String::from_utf8_lossy(&bytes).contains("D:20261222000001-03'00"));
}

fn name_only_with_today() -> Value {
    let mut definition = name_only_definition();
    definition["body"][0]["content"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "variable", "key": "date.today" }));
    definition["body"][0]["content"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "variable", "key": "date.today_words" }));
    definition["body"][0]["content"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "variable", "key": "document.number" }));
    definition
}

fn purge_event() -> EventEnvelope {
    EventEnvelope::new(
        &Actor::system(None, uuid(C0)),
        &CompanyPurged {
            company_id: uuid(C0),
        },
    )
}

#[sqlx::test(migrations = false)]
async fn the_purge_deletes_the_pdfs_then_the_rows_once_and_only_of_that_company(pool: PgPool) {
    let world = world(pool.clone()).await;
    let template = world.template("Contrato", contract_definition()).await;
    for _ in 0..2 {
        let issued = world
            .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
            .await;
        assert_eq!(issued.status, StatusCode::CREATED);
    }
    let other_template = {
        let created = world
            .call(
                As::OtherOwner,
                Method::POST,
                "/printable-forms/templates",
                Some(json!({ "name": "De outra empresa", "kind": "document" })),
            )
            .await;
        assert_eq!(created.status, StatusCode::CREATED);
        created.data()["id"].as_str().unwrap().to_string()
    };
    assert_eq!(world.rows().await, 2);
    assert_eq!(world.pdfs.inner.keys().len(), 2);

    let subscriber = super::super::events::subscribers(
        pool.clone(),
        world.pdfs.clone(),
        Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
    )
    .into_iter()
    .next()
    .unwrap();
    assert_eq!(subscriber.event_type(), "CompanyPurged");
    let event = purge_event();

    *world.pdfs.failing_delete.lock().unwrap() = true;
    assert!(subscriber.handle(&event).await.is_err());
    assert_eq!(
        world.rows().await,
        2,
        "a failed PDF delete keeps the rows to retry"
    );
    *world.pdfs.failing_delete.lock().unwrap() = false;

    subscriber.handle(&event).await.unwrap();
    assert_eq!(world.rows().await, 0);
    assert!(
        world.pdfs.inner.keys().is_empty(),
        "the company's PDFs are gone"
    );
    let seen = world.pdfs.rows_seen_at_delete.lock().unwrap().clone();
    assert_eq!(
        seen,
        [2, 2, 0],
        "the PDFs are deleted while the rows still exist, and once more after them"
    );
    let templates: i64 =
        sqlx::query_scalar("SELECT count(*) FROM printable_forms.templates WHERE company_id = $1")
            .bind(uuid(C0))
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!(templates, 0);
    let versions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM printable_forms.template_versions WHERE company_id = $1",
    )
    .bind(uuid(C0))
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(versions, 0);
    let counters: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.form_counters")
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(counters, 0);
    let other: i64 =
        sqlx::query_scalar("SELECT count(*) FROM printable_forms.templates WHERE company_id = $1")
            .bind(uuid(C1))
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!(other, 1, "{other_template} of another company stays");

    let audits = |action: &'static str| {
        let pool = world.pool.clone();
        async move {
            let payloads: Vec<Value> = sqlx::query_scalar("SELECT payload FROM outbox.events")
                .fetch_all(&pool)
                .await
                .unwrap();
            payloads
                .iter()
                .filter(|payload| payload.to_string().contains(action))
                .count()
        }
    };
    assert_eq!(audits("printable_forms.company_purged").await, 1);
    subscriber.handle(&event).await.unwrap();
    assert_eq!(
        audits("printable_forms.company_purged").await,
        1,
        "the same event twice changes nothing"
    );
    let inbox: i64 = sqlx::query_scalar("SELECT count(*) FROM printable_forms.inbox")
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(inbox, 1);
    subscriber.handle(&purge_event()).await.unwrap();
    assert_eq!(world.rows().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_issue_audit_carries_the_printed_partner_and_never_the_values(pool: PgPool) {
    let world = world(pool).await;
    let ficha = world.template("Ficha", ficha_definition()).await;
    let mut values = ficha_values();
    values["f_qtdsacas"] = json!("7351926.5");
    values["f_precosca"] = json!(739_158_264);
    let issued = world
        .issue(As::IssuerPartner, ficha, Some(uuid(1)), values)
        .await;
    assert_eq!(issued.status, StatusCode::CREATED);
    let payloads: Vec<Value> =
        sqlx::query_scalar("SELECT payload FROM outbox.events ORDER BY created_at, id")
            .fetch_all(&world.pool)
            .await
            .unwrap();
    let event = payloads
        .iter()
        .find(|payload| payload.to_string().contains("printable_forms.form.issue"))
        .unwrap();
    let body = event.get("payload").unwrap_or(event);
    assert_eq!(body["subject_ids"], json!([uuid(1)]));
    assert_eq!(body["after"]["number"], 1);
    assert_eq!(body["after"]["data_source"], "partner");
    assert_eq!(body["personal_fields"], json!(["/template_name"]));
    let text = event.to_string();
    for secret in [
        "Soja",
        "7351926",
        "7.351.926",
        "7391582",
        "7.391.582",
        "529.982",
        "987654321",
    ] {
        assert!(!text.contains(secret), "{secret} in the audit");
    }
    let _ = agro_boa_safra;
}

#[sqlx::test(migrations = false)]
async fn a_request_id_replays_only_for_its_issuer_and_template_else_409(pool: PgPool) {
    let world = world(pool).await;
    let template = world.template("Contrato", contract_definition()).await;
    let other_template = world.template("Outro", contract_definition()).await;
    let request = Uuid::now_v7();
    let first = world
        .issue_with(As::IssuerAll, request, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(first.status, StatusCode::CREATED);

    let colleague = world
        .issue_with(
            As::IssuerColleague,
            request,
            template,
            Some(uuid(4)),
            json!({}),
        )
        .await;
    assert_eq!(
        colleague.status,
        StatusCode::CONFLICT,
        "{:?}",
        colleague.json()
    );
    assert_eq!(colleague.code(), "conflict");
    assert_eq!(
        colleague.message(),
        "Este pedido de emissão já foi usado em outro documento."
    );
    assert!(
        colleague.json()["data"].is_null(),
        "the document is not leaked"
    );
    let elsewhere = world
        .issue_with(
            As::IssuerAll,
            request,
            other_template,
            Some(uuid(4)),
            json!({}),
        )
        .await;
    assert_eq!(elsewhere.status, StatusCode::CONFLICT);
    let same = world
        .issue_with(As::IssuerAll, request, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(world.rows().await, 1);
    assert_eq!(world.counter(other_template).await, None);
}

#[sqlx::test(migrations = false)]
async fn a_template_row_locked_by_another_transaction_answers_503_render_busy_with_no_number(
    pool: PgPool,
) {
    let world = world(pool.clone()).await;
    let template = world.template("Contrato", contract_definition()).await;
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM printable_forms.templates WHERE id = $1 FOR UPDATE")
        .bind(template)
        .execute(&mut *holder)
        .await
        .unwrap();
    let started = Instant::now();
    let blocked = world
        .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
        .await;
    assert!(
        started.elapsed() >= Duration::from_secs(14),
        "waits for the lock timeout"
    );
    assert_eq!(
        blocked.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "{:?}",
        blocked.json()
    );
    assert_eq!(blocked.code(), "render_busy");
    holder.rollback().await.unwrap();
    assert_eq!(world.counter(template).await, None);
    let after = world
        .issue(As::IssuerAll, template, Some(uuid(4)), json!({}))
        .await;
    assert_eq!(after.data()["number"], 1);
}

#[sqlx::test(migrations = false)]
async fn the_issued_list_refuses_a_search_over_two_hundred_characters(pool: PgPool) {
    let world = world(pool).await;
    let fine = "a".repeat(200);
    let long = "a".repeat(201);
    let ok = world
        .call(
            As::Reader,
            Method::GET,
            &format!("/printable-forms/issued?search={fine}"),
            None,
        )
        .await;
    assert_eq!(ok.status, StatusCode::OK);
    let refused = world
        .call(
            As::Reader,
            Method::GET,
            &format!("/printable-forms/issued?search={long}"),
            None,
        )
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.code(), "invalid");
    let templates = world
        .call(
            As::Manager,
            Method::GET,
            &format!("/printable-forms/templates?search={long}"),
            None,
        )
        .await;
    assert_eq!(templates.status, StatusCode::UNPROCESSABLE_ENTITY);
    let picker_template = world.template("Contrato", contract_definition()).await;
    let picker = world
        .call(
            As::IssuerAll,
            Method::GET,
            &format!("/printable-forms/templates/{picker_template}/contracts?search={long}"),
            None,
        )
        .await;
    assert_eq!(picker.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = false)]
async fn the_issued_list_refuses_a_malformed_date_with_400(pool: PgPool) {
    let world = world(pool).await;

    for query in ["from=2026-13-01", "to=abc"] {
        let refused = world
            .call(
                As::Reader,
                Method::GET,
                &format!("/printable-forms/issued?{query}"),
                None,
            )
            .await;

        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(refused.code(), "bad_request", "{query}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_issued_list_refuses_a_date_outside_the_window_with_422_on_its_field(pool: PgPool) {
    let world = world(pool).await;

    for (query, field) in [("from=3000-01-01", "from"), ("to=1999-12-31", "to")] {
        let refused = world
            .call(
                As::Reader,
                Method::GET,
                &format!("/printable-forms/issued?{query}"),
                None,
            )
            .await;

        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(refused.json()["error"]["field"], field, "{query}");
        assert_eq!(
            refused.message(),
            "Informe uma data entre 01/01/2000 e 31/12/2100.",
            "{query}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_document_prints_the_images_of_its_company_and_none_of_another(pool: PgPool) {
    let world = world(pool.clone()).await;
    world.add_images().await;
    let template = world
        .template("Contrato", document_definition_json(&designed()))
        .await;

    let preview = world.preview_of(template).await;
    assert_eq!(preview.status, StatusCode::OK, "{:?}", preview.json());
    let page = preview.data()["pages"][0].as_str().unwrap().to_string();
    assert_eq!(page.matches("data:image/").count(), 2);
    let issue = || world.issue(As::IssuerAll, template, Some(uuid(4)), json!({}));
    let issued = issue().await;
    assert_eq!(issued.status, StatusCode::CREATED, "{:?}", issued.json());

    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "BEGIN; SET LOCAL session_replication_role = replica;
         UPDATE printable_forms.logos SET company_id = '{}'; COMMIT;",
        uuid(C1)
    )))
    .execute(&pool)
    .await
    .unwrap();
    for refused in [world.preview_of(template).await, issue().await] {
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused.code(), "invalid");
        assert_eq!(
            refused.message(),
            "Uma imagem deste modelo não foi encontrada. Avise quem edita os modelos da companhia."
        );
    }
    assert_eq!(world.rows().await, 1);
    assert_eq!(world.counter(template).await, Some(1));
}

#[sqlx::test(migrations = false)]
async fn a_replaced_or_removed_company_logo_changes_only_the_next_documents(pool: PgPool) {
    let world = world(pool.clone()).await;
    let mut definition = designed_contract();
    definition["header"]["logo"] = json!({ "source": "company" });
    let template = world.template("Contrato", definition).await;
    let issue = || world.issue(As::IssuerAll, template, Some(uuid(4)), json!({}));

    let mut documents = Vec::new();
    for logo in [
        FoundLogo::None,
        company_logo(&printed(90, 60, ImagePurpose::Logo).await),
        company_logo(&printed(60, 90, ImagePurpose::Logo).await),
        FoundLogo::None,
    ] {
        let hash = match &logo {
            FoundLogo::Found(logo) => Some(logo.sha256.clone()),
            _ => None,
        };
        world.library.logos.set(uuid(C0), logo);
        let issued = issue().await;
        assert_eq!(issued.status, StatusCode::CREATED, "{:?}", issued.json());
        let pdf = world.pdf(&issued).await;
        documents.push((issued, pdf, hash));
    }

    for (issued, pdf, hash) in &documents {
        assert_eq!(&world.pdf(issued).await, pdf);
        let recorded: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT logo_sha256 FROM printable_forms.issued_forms WHERE id = $1::uuid",
        )
        .bind(issued.data()["id"].as_str().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(&recorded, hash);
    }

    world.library.logos.set(uuid(C0), FoundLogo::WithoutFile);
    let refused = issue().await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.message(),
        "O logotipo da companhia não foi encontrado. Envie-o de novo nas configurações da companhia."
    );
}

fn ten_pages_with_the_company_logo() -> Value {
    let paragraph =
        |content: Value| json!({ "type": "paragraph", "align": "left", "content": [content] });
    let line = paragraph(json!({ "type": "text", "text": "a" }));
    let mut body = vec![line.clone(); 20];
    body.push(paragraph(
        json!({ "type": "free_field", "id": "f_longotxt" }),
    ));
    for _ in 0..9 {
        body.push(json!({ "type": "page_break" }));
        body.push(line.clone());
    }
    let mut definition = designed_contract();
    definition["data_source"] = json!("none");
    definition["partner_role"] = Value::Null;
    definition["header"]["logo"] = json!({ "source": "company" });
    definition["free_fields"] = json!([{
        "id": "f_longotxt", "label": "Texto", "type": "long_text",
        "max_chars": 1000, "required": false
    }]);
    definition["body"] = json!(body);
    definition["signatures"] = Value::Null;
    definition
}

#[sqlx::test(migrations = false)]
async fn a_taller_company_logo_that_passes_ten_pages_refuses_the_issue_and_takes_no_number(
    pool: PgPool,
) {
    let world = world(pool).await;
    let template = world
        .template("No limite", ten_pages_with_the_company_logo())
        .await;
    let lines = |count: usize| json!({ "f_longotxt": vec!["a"; count].join("\n") });
    let preview = async |count: usize| {
        let reply = world
            .call(
                As::IssuerBare,
                Method::POST,
                &format!("/printable-forms/templates/{template}/issue-preview"),
                Some(json!({ "template_version": 1, "free_values": lines(count) })),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
        reply.data()
    };
    let mut full = 1;
    while preview(full + 1).await["too_long"] == false {
        full += 1;
    }
    let issue = |count: usize| world.issue(As::IssuerBare, template, None, lines(count));

    let first = issue(full).await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.json());
    assert_eq!(first.data()["page_count"], 10);

    let square = company_logo(&printed(60, 60, ImagePurpose::Logo).await);
    world.library.logos.set(uuid(C0), square);
    assert_eq!(preview(full).await["too_long"], true);
    let refused = issue(full).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.code(), "document_too_long");
    assert_eq!(
        refused.message(),
        "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo."
    );
    assert_eq!(refused.json()["error"]["page_count"], 11);
    assert_eq!(world.counter(template).await, Some(1));
    assert_eq!(world.rows().await, 1);
    assert_eq!(world.pdfs.inner.keys().len(), 1);

    let shortened = issue(1).await;
    assert_eq!(
        shortened.status,
        StatusCode::CREATED,
        "{:?}",
        shortened.json()
    );
    assert_eq!(shortened.data()["number"], 2);
    assert_eq!(shortened.data()["page_count"], 10);
}
