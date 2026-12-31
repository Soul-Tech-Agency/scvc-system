//! "Criar conta a partir das duplicatas" over HTTP (ADR 0018 Decision 9, validation "HTTP":
//! 401 / 403 / 404 per route, another company's note).
use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::nfe::{CompanyRole, Duplicata, FutureDelivery, NoteDirection};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, Caller, CallerKind};
use sqlx::PgPool;
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

use super::title_from_fiscal_note::{FiscalNoteTitlesApiDoc, fiscal_note_titles_router};
use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
use crate::application::ports::fiscal_note_reader::{NoteForTitle, NoteMark};
use crate::infra::database::document_tests::Docs;

struct Api {
    docs: Docs,
    notes: Arc<FakeFiscalNoteReader>,
    router: axum::Router,
}

pub(super) fn note(invoice_id: Uuid, partner_id: Option<Uuid>) -> NoteForTitle {
    NoteForTitle {
        invoice_id,
        number: "981".to_string(),
        issued_on: "2026-10-01".parse().unwrap(),
        recorded_month: None,
        total: 90_000,
        company_role: CompanyRole::Recipient,
        cte: false,
        partner_id,
        duplicatas: vec![
            Duplicata {
                position: 1,
                number: None,
                due_on: "2026-10-15".parse().unwrap(),
                amount: 45_000,
            },
            Duplicata {
                position: 2,
                number: None,
                due_on: "2099-12-15".parse().unwrap(),
                amount: 45_000,
            },
        ],
        operation: None,
        mark: NoteMark::WithoutXml,
        xml_sha256: None,
        active: true,
    }
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        let docs = Docs::new(pool).await;
        let notes = Arc::new(FakeFiscalNoteReader::default());
        let ports = docs.kit.ports.clone();
        let router = fiscal_note_titles_router(
            pool.clone(),
            ports.partners,
            ports.products,
            ports.harvests,
            ports.tickets,
            ports.stock,
            ports.members,
            ports.plantings,
            ports.purchase_requests,
            notes.clone(),
        );
        Self {
            docs,
            notes,
            router,
        }
    }

    fn note(&self, partner_id: Option<Uuid>) -> Uuid {
        let invoice_id = Uuid::now_v7();
        self.notes
            .insert(self.docs.company_id(), note(invoice_id, partner_id));
        invoice_id
    }

    async fn call(
        &self,
        granted: Option<&[&str]>,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        if let Some(granted) = granted {
            let user_id = Uuid::now_v7();
            let owner = granted == ["owner"];
            request
                .extensions_mut()
                .insert(Caller::new(None, CallerKind::User(user_id)));
            request.extensions_mut().insert(Actor::user(
                None,
                user_id,
                self.docs.company_id(),
                owner,
                granted
                    .iter()
                    .filter(|_| !owner)
                    .map(|permission| permission.to_string())
                    .collect::<BTreeSet<_>>(),
            ));
        } else {
            // The auth middleware marks a request without credentials as anonymous.
            request
                .extensions_mut()
                .insert(Caller::new(None, CallerKind::Anonymous));
        }
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn draft(&self, granted: &[&str], invoice_id: Uuid) -> (StatusCode, Value) {
        self.call(
            Some(granted),
            Method::GET,
            &format!("/fiscal-notes/{invoice_id}/title-draft"),
            None,
        )
        .await
    }

    async fn create(&self, granted: &[&str], body: Value) -> (StatusCode, Value) {
        self.call(
            Some(granted),
            Method::POST,
            "/titles/from-fiscal-note",
            Some(body),
        )
        .await
    }
}

const OWNER: &[&str] = &["owner"];
const CREATOR: &[&str] = &["title:create", "invoice:read", "title:read"];

#[sqlx::test(migrations = false)]
async fn the_draft_previews_and_the_confirm_creates_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    let invoice_id = api.note(Some(api.docs.kit.supplier));

    let (status, draft) = api.draft(CREATOR, invoice_id).await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    let data = &draft["data"];
    let mut keys: Vec<&str> = data
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "description",
            "draft_sha256",
            "existing_title",
            "installments",
            "invoice_id",
            "kind",
            "note_mark",
            "note_total",
            "partner",
            "partner_missing",
            "total",
            "warnings",
        ]
    );
    assert_eq!(data["kind"], "payable");
    assert_eq!(
        data["partner"],
        json!({ "id": api.docs.kit.supplier, "name": "Posto Estrada" })
    );
    assert_eq!(data["partner_missing"], false);
    assert_eq!(
        data["installments"],
        json!([
            { "number": 1, "due_on": "2026-10-15", "amount": 45_000 },
            { "number": 2, "due_on": "2099-12-15", "amount": 45_000 },
        ])
    );
    assert_eq!(data["note_mark"], "without_xml");
    assert_eq!(
        data["warnings"],
        json!({
            "total_differs": false,
            "past_due": { "count": 1 },
            "registered": [],
            "from_producer": false,
            "file_unread": false,
        })
    );
    assert_eq!(data["existing_title"], Value::Null);
    assert_eq!(data["description"], "NF-e 981 – Posto Estrada");

    let body = json!({
        "invoice_id": invoice_id,
        "category_id": api.docs.expense.id(),
        "draft_sha256": data["draft_sha256"],
    });
    let (status, created) = api.create(CREATOR, body.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["created"], true);
    assert_eq!(created["data"]["origin"], "manual");
    assert_eq!(created["data"]["amount"], 90_000);
    assert_eq!(created["data"]["partner_name"], "Posto Estrada");
    assert_eq!(created["data"]["installments"].as_array().unwrap().len(), 2);

    let (status, again) = api.create(CREATOR, body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["created"], false);
    assert_eq!(again["data"]["id"], created["data"]["id"]);

    // Without title:read the existing title is hidden, never a second one.
    let (status, hidden) = api.create(&["title:create", "invoice:read"], body).await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden, json!({ "created": false, "data": null }));
    let (_, draft) = api
        .draft(&["title:create", "invoice:read"], invoice_id)
        .await;
    assert_eq!(draft["data"]["existing_title"], json!({ "hidden": true }));
    let (_, draft) = api.draft(CREATOR, invoice_id).await;
    assert_eq!(
        draft["data"]["existing_title"],
        json!({
            "id": created["data"]["id"],
            "kind": "payable",
            "description": "NF-e 981 – Posto Estrada",
        })
    );
}

#[sqlx::test(migrations = false)]
async fn each_route_answers_401_403_and_404(pool: PgPool) {
    let api = Api::new(&pool).await;
    let invoice_id = api.note(Some(api.docs.kit.supplier));
    let body = json!({
        "invoice_id": invoice_id,
        "category_id": api.docs.expense.id(),
        "draft_sha256": "x",
    });

    let (status, _) = api
        .call(
            None,
            Method::GET,
            &format!("/fiscal-notes/{invoice_id}/title-draft"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = api
        .call(
            None,
            Method::POST,
            "/titles/from-fiscal-note",
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    for granted in [&["title:create"][..], &["invoice:read", "title:read"][..]] {
        let (status, error) = api.draft(granted, invoice_id).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
        let (status, error) = api.create(granted, body.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    }

    // Another company's note (the reader answers per company), an unknown one, a removed one.
    let foreign = Uuid::now_v7();
    api.notes
        .insert(Uuid::now_v7(), note(foreign, Some(api.docs.kit.supplier)));
    let removed = api.note(Some(api.docs.kit.supplier));
    api.notes
        .change(api.docs.company_id(), removed, |note| note.active = false);
    for missing in [foreign, Uuid::now_v7(), removed] {
        let (status, error) = api.draft(OWNER, missing).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{error}");
        assert_eq!(error["error"]["code"], "not_found");
        let (status, error) = api
            .create(
                OWNER,
                json!({
                    "invoice_id": missing,
                    "category_id": api.docs.expense.id(),
                    "draft_sha256": "x",
                }),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{error}");
    }
    let titles: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.titles WHERE fiscal_invoice_id IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(titles, 0);
}

#[sqlx::test(migrations = false)]
async fn the_refusals_carry_their_codes(pool: PgPool) {
    let api = Api::new(&pool).await;
    let invoice_id = api.note(Some(api.docs.kit.supplier));

    let (status, error) = api
        .create(
            OWNER,
            json!({
                "invoice_id": invoice_id,
                "category_id": api.docs.expense.id(),
                "draft_sha256": "stale",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "fiscal_note_draft_changed");

    let (status, error) = api
        .create(
            OWNER,
            json!({
                "invoice_id": invoice_id,
                "category_id": api.docs.expense.id(),
                "draft_sha256": "x",
                "operation": "purchase",
            }),
        )
        .await;
    assert!(status.is_client_error(), "{error}");

    let orphan = api.note(None);
    let (status, draft) = api.draft(OWNER, orphan).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(draft["data"]["partner"], Value::Null);
    assert_eq!(draft["data"]["partner_missing"], true);
    let (status, error) = api
        .create(
            OWNER,
            json!({
                "invoice_id": orphan,
                "category_id": api.docs.expense.id(),
                "draft_sha256": draft["data"]["draft_sha256"],
            }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "partner_missing");
    assert_eq!(
        error["error"]["message"],
        "Cadastre o parceiro da nota antes de criar a conta."
    );

    let bare = api.note(Some(api.docs.kit.supplier));
    api.notes
        .change(api.docs.company_id(), bare, |note| note.duplicatas.clear());
    let (status, error) = api.draft(OWNER, bare).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "fiscal_note_without_duplicatas");

    let entry = api.note(Some(api.docs.kit.supplier));
    api.notes.set_direction(entry, Some(NoteDirection::Inbound));
    let (status, error) = api.draft(OWNER, entry).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "fiscal_note_is_entry");

    let trip = api.note(Some(api.docs.kit.supplier));
    api.notes.set_future_delivery(trip, FutureDelivery::Trip);
    let (status, error) = api.draft(OWNER, trip).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "fiscal_note_future_delivery");
}

#[sqlx::test(migrations = false)]
async fn a_producer_s_note_without_a_readable_file_warns_and_waits_for_the_person(pool: PgPool) {
    let api = Api::new(&pool).await;
    let producer = api.docs.kit.producer;
    api.docs
        .kit
        .partners
        .set_types(api.docs.company_id(), producer, &[PartnerType::Producer]);
    let invoice_id = api.note(Some(producer));
    api.notes.set_direction(invoice_id, None);

    let (status, draft) = api.draft(CREATOR, invoice_id).await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    assert_eq!(draft["data"]["warnings"]["from_producer"], true);
    assert_eq!(draft["data"]["warnings"]["file_unread"], true);

    let mut body = json!({
        "invoice_id": invoice_id,
        "category_id": api.docs.expense.id(),
        "draft_sha256": draft["data"]["draft_sha256"],
    });
    let (status, error) = api.create(CREATOR, body.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["error"]["code"], "fiscal_note_unread");

    body["confirm_duplicate"] = json!(true);
    let (status, created) = api.create(CREATOR, body).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
}

#[test]
fn the_openapi_document_lists_both_routes() {
    let doc = serde_json::to_value(FiscalNoteTitlesApiDoc::openapi()).unwrap();
    let paths = doc["paths"].as_object().unwrap();
    assert_eq!(
        paths["/fiscal-notes/{invoice_id}/title-draft"]["get"]["operationId"],
        "finance_fiscal_note_title_draft"
    );
    assert_eq!(
        paths["/titles/from-fiscal-note"]["post"]["operationId"],
        "finance_title_from_fiscal_note"
    );
}
