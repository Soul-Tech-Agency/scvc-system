//! A stored file whose save is cut or fails around its COMMIT: the object goes only when the
//! database says its row was not saved.
mod lost_answer;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};
use shared_kernel::nfe::TrustAnchors;
use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
use sqlx::{Connection, PgConnection, PgPool};
use tower::ServiceExt;
use uuid::Uuid;

use lost_answer::{LostAttachmentAnswer, LostDocumentAnswer};

use super::{documents_router, router, service_contracts_router};
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::usecases::contract_attachment::send::{
    SendContractAttachmentRequest, SendContractAttachmentUseCase,
};
use crate::application::usecases::document::create::{CreateDocumentUseCase, CreateForm};
use crate::application::usecases::document::replace::{ReplaceDocumentUseCase, ReplaceForm};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::infra::database::document_tests::{
    Check, Docs, NF_KEY, body, fields, form, pdf, saved, xml,
};

const GATE: i64 = 40_290;
const TABLES: [&str; 4] = [
    "document_versions",
    "contract_attachments",
    "partner_contract_attachments",
    "service_contract_attachments",
];

const BOUNDARY: &str = "scvc-boundary";

pub(super) struct Target {
    pub(super) uri: String,
    pub(super) parts: Vec<(&'static str, String)>,
}

pub(super) struct Http {
    pub(super) docs: Docs,
    router: Router,
    actor: Actor,
}

impl Http {
    pub(super) async fn new(pool: &PgPool) -> Self {
        let docs = Docs::new(pool).await;
        let ports = docs.kit.ports.clone();
        let router = router(
            pool.clone(),
            ports.partners.clone(),
            ports.products.clone(),
            ports.harvests.clone(),
            ports.tickets.clone(),
            ports.stock.clone(),
            ports.members.clone(),
            ports.plantings.clone(),
            ports.purchase_requests.clone(),
            docs.kit.storage.clone(),
        )
        .merge(service_contracts_router(
            pool.clone(),
            ports.partners.clone(),
            ports.products.clone(),
            ports.harvests.clone(),
            ports.tickets.clone(),
            ports.stock.clone(),
            ports.members.clone(),
            ports.plantings.clone(),
            ports.purchase_requests.clone(),
            docs.kit.storage.clone(),
        ))
        .merge(documents_router(
            pool.clone(),
            ports.partners,
            ports.products,
            ports.harvests,
            ports.tickets,
            ports.stock,
            ports.members,
            ports.plantings,
            ports.purchase_requests,
            docs.kit.storage.clone(),
            docs.fiscal.clone(),
            TrustAnchors::empty(),
        ));
        let actor = docs.owner();
        Self {
            docs,
            router,
            actor,
        }
    }

    pub(super) async fn send(&self, mut request: Request<Body>) -> (StatusCode, Value) {
        let extensions = request.extensions_mut();
        extensions.insert(Caller::new(
            None,
            CallerKind::User(self.actor.user_id().unwrap()),
        ));
        extensions.insert(self.actor.clone());
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    pub(super) async fn send_file(&self, target: &Target, bytes: &[u8]) -> (StatusCode, Value) {
        let mut form = String::new();
        for (name, value) in &target.parts {
            form.push_str(&format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            ));
        }
        form.push_str(&format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\n\r\n"
        ));
        let form = [
            form.as_bytes(),
            bytes,
            format!("\r\n--{BOUNDARY}--\r\n").as_bytes(),
        ]
        .concat();
        self.send(
            Request::post(&target.uri)
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .header("idempotency-key", Uuid::now_v7().to_string())
                .body(Body::from(form))
                .unwrap(),
        )
        .await
    }

    pub(super) async fn created(&self, uri: &str, body: Value) -> Uuid {
        let (status, body) = self
            .send(
                Request::post(uri)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{uri}: {body}");
        serde_json::from_value(body["data"]["id"].clone()).unwrap()
    }

    async fn contract(&self) -> Uuid {
        let kit = &self.docs.kit;
        self.created(
            "/contracts",
            json!({
                "kind": "purchase", "partner_id": kit.producer, "product_id": kit.soybean.id,
                "harvest_id": kit.harvest.id, "quantity": 6_000_000,
                "delivery_from": "2026-01-01", "delivery_until": "2026-06-30",
                "pricing": "fixed", "price_per_sack": 6_000, "payment_modality": "on_delivery"
            }),
        )
        .await
    }

    async fn partner_contract(&self) -> Uuid {
        let kit = &self.docs.kit;
        let settings = json!({ "shareholder_ids": [kit.producer] });
        let (status, body) = self
            .send(
                Request::patch("/finance/settings")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(settings.to_string()))
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        self.created(
            "/partner-contracts",
            json!({
                "seller_id": kit.producer, "buyer_id": kit.buyer,
                "product_id": kit.soybean.id, "harvest_id": kit.harvest.id,
                "quantity": 60_000_000, "price_per_sack": 13_000,
                "delivery_from": "2026-03-01", "delivery_until": "2026-05-31"
            }),
        )
        .await
    }

    async fn service_contract(&self) -> Uuid {
        let kit = &self.docs.kit;
        self.created(
            "/service-contracts",
            json!({
                "partner_id": kit.producer, "product_id": kit.soybean.id,
                "harvest_id": kit.harvest.id, "payment_modality": "term",
                "payment_term_days": 30, "delivery_from": "2026-11-01",
                "delivery_until": "2026-11-30",
                "lines": [{ "service_type": "cleaning", "pricing": "per_sack", "price": 150 }]
            }),
        )
        .await
    }

    /// The five routes that store a file.
    async fn targets(&self) -> Vec<Target> {
        let title = self.docs.title().await.id();
        let replaced = self
            .docs
            .attach(
                form(DocType::Outro, &[LinkTarget::Title(title)]),
                pdf("replaced"),
            )
            .await
            .view
            .document
            .id();
        let of = |uri: String| Target {
            uri,
            parts: Vec::new(),
        };
        vec![
            Target {
                uri: "/documents".to_string(),
                parts: vec![
                    ("type", "outro".to_string()),
                    (
                        "links",
                        json!([{ "target": "title", "id": title }]).to_string(),
                    ),
                ],
            },
            of(format!("/documents/{replaced}/replace")),
            of(format!("/contracts/{}/attachments", self.contract().await)),
            of(format!(
                "/partner-contracts/{}/attachments",
                self.partner_contract().await
            )),
            of(format!(
                "/service-contracts/{}/attachments",
                self.service_contract().await
            )),
        ]
    }

    fn holds(&self, bytes: &[u8]) -> bool {
        let storage = &self.docs.kit.storage;
        storage
            .keys()
            .iter()
            .any(|key| storage.object(key).as_deref() == Some(bytes))
    }
}

/// A deferred trigger holds every COMMIT that saved a file until the test opens the gate.
pub(super) async fn gate_commits(pool: &PgPool) {
    let mut sql = format!(
        "CREATE FUNCTION public.hold_commit() RETURNS trigger LANGUAGE plpgsql AS
         $$ BEGIN PERFORM pg_advisory_xact_lock({GATE}); RETURN NULL; END $$;"
    );
    for table in TABLES {
        sql.push_str(&format!(
            "CREATE CONSTRAINT TRIGGER hold_commit AFTER INSERT ON finance.{table}
             DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION public.hold_commit();"
        ));
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

/// The backends of this database that wait for a lock.
async fn waiting(admin: &mut PgConnection) -> Vec<i32> {
    sqlx::query_scalar(
        "SELECT pid FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock' ORDER BY pid",
    )
    .fetch_all(admin)
    .await
    .unwrap()
}

pub(super) async fn wait_for(admin: &mut PgConnection, count: usize) -> Vec<i32> {
    for _ in 0..6_000 {
        let pids = waiting(admin).await;
        if pids.len() == count {
            return pids;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{count} waiting backends expected");
}

pub(super) async fn hold(admin: &mut PgConnection, held: bool) {
    let sql = if held {
        "SELECT pg_advisory_lock($1)"
    } else {
        "SELECT pg_advisory_unlock($1)"
    };
    sqlx::query(sql).bind(GATE).execute(admin).await.unwrap();
}

pub(super) async fn rows(admin: &mut PgConnection) -> i64 {
    sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM finance.document_versions)
              + (SELECT count(*) FROM finance.contract_attachments)
              + (SELECT count(*) FROM finance.partner_contract_attachments)
              + (SELECT count(*) FROM finance.service_contract_attachments)",
    )
    .fetch_one(admin)
    .await
    .unwrap()
}

/// Sends a file and drops the request while its COMMIT waits at the gate. Answers the backends
/// of the COMMIT and of the confirmation, which waits for it.
async fn dropped_in_its_commit(
    http: &Arc<Http>,
    admin: &mut PgConnection,
    target: Target,
    bytes: Vec<u8>,
) -> (i32, i32) {
    hold(admin, true).await;
    let sender = http.clone();
    let request = tokio::spawn(async move { sender.send_file(&target, &bytes).await });
    let commit = wait_for(admin, 1).await[0];
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    let probe = wait_for(admin, 2)
        .await
        .into_iter()
        .find(|pid| *pid != commit)
        .unwrap();
    (commit, probe)
}

async fn setup(pool: &PgPool) -> (Arc<Http>, PgConnection, Vec<Target>) {
    let http = Arc::new(Http::new(pool).await);
    let targets = http.targets().await;
    gate_commits(pool).await;
    let admin = PgConnection::connect_with(&pool.connect_options())
        .await
        .unwrap();
    (http, admin, targets)
}

pub(super) async fn settled(admin: &mut PgConnection) {
    wait_for(admin, 0).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
}

#[sqlx::test(migrations = false)]
async fn a_dropped_request_waits_for_its_commit_and_keeps_the_saved_file(pool: PgPool) {
    let (http, mut admin, targets) = setup(&pool).await;
    for target in targets {
        let uri = target.uri.clone();
        let bytes = pdf(&format!("commits {uri}"));
        let before = rows(&mut admin).await;

        dropped_in_its_commit(&http, &mut admin, target, bytes.clone()).await;
        assert_eq!(rows(&mut admin).await, before, "{uri}: not committed yet");
        assert!(http.holds(&bytes), "{uri}: kept while the COMMIT runs");
        hold(&mut admin, false).await;
        settled(&mut admin).await;

        assert_eq!(rows(&mut admin).await, before + 1, "{uri}");
        assert!(http.holds(&bytes), "{uri}: a saved row lost its file");
    }
}

#[sqlx::test(migrations = false)]
async fn a_dropped_request_whose_commit_fails_leaves_no_file(pool: PgPool) {
    let (http, mut admin, targets) = setup(&pool).await;
    for target in targets {
        let uri = target.uri.clone();
        let bytes = pdf(&format!("fails {uri}"));
        let before = rows(&mut admin).await;

        let (commit, _) = dropped_in_its_commit(&http, &mut admin, target, bytes.clone()).await;
        sqlx::query("SELECT pg_cancel_backend($1)")
            .bind(commit)
            .execute(&mut admin)
            .await
            .unwrap();
        settled(&mut admin).await;
        hold(&mut admin, false).await;

        assert_eq!(rows(&mut admin).await, before, "{uri}");
        assert!(!http.holds(&bytes), "{uri}: an unsaved file stayed");
    }
}

#[sqlx::test(migrations = false)]
async fn a_confirmation_that_fails_keeps_the_file(pool: PgPool) {
    let (http, mut admin, targets) = setup(&pool).await;
    for target in targets {
        let uri = target.uri.clone();
        let bytes = pdf(&format!("unknown {uri}"));

        let (commit, probe) = dropped_in_its_commit(&http, &mut admin, target, bytes.clone()).await;
        sqlx::query("SELECT pg_cancel_backend($1)")
            .bind(probe)
            .execute(&mut admin)
            .await
            .unwrap();
        assert_eq!(wait_for(&mut admin, 1).await, [commit]);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(http.holds(&bytes), "{uri}: deleted without an answer");
        hold(&mut admin, false).await;
        settled(&mut admin).await;

        assert!(http.holds(&bytes), "{uri}");
    }
}

/// Every COMMIT that saves a file fails, so nothing is saved.
async fn refuse_commits(pool: &PgPool) {
    let mut sql = "CREATE FUNCTION public.refuse_commit() RETURNS trigger LANGUAGE plpgsql AS
         $$ BEGIN RAISE EXCEPTION 'refused'; END $$;"
        .to_string();
    for table in TABLES {
        sql.push_str(&format!(
            "CREATE CONSTRAINT TRIGGER refuse_commit AFTER INSERT ON finance.{table}
             DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION public.refuse_commit();"
        ));
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_save_that_did_not_happen_leaves_no_file(pool: PgPool) {
    let http = Http::new(&pool).await;
    let targets = http.targets().await;
    refuse_commits(&pool).await;
    let mut admin = pool.acquire().await.unwrap();
    let before = (rows(&mut admin).await, http.docs.kit.storage.keys());
    for target in targets {
        let (status, body) = http.send_file(&target, &pdf(&target.uri)).await;

        assert_eq!(
            status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{}: {body}",
            target.uri
        );
        let after = (rows(&mut admin).await, http.docs.kit.storage.keys());
        assert_eq!(after, before, "{}", target.uri);
    }
}

struct NoNames;

#[async_trait]
impl MemberDirectory for NoNames {
    async fn names(&self, _: Uuid, _: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Err(UseCaseError::NotFound("member"))
    }

    async fn company_names(
        &self,
        _: Uuid,
        _: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Err(UseCaseError::NotFound("member"))
    }
}

#[sqlx::test(migrations = false)]
async fn an_error_after_a_document_was_saved_keeps_its_file(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let mut documents = docs.documents();
    documents.ports.members = Arc::new(NoNames);
    let usecase = CreateDocumentUseCase::new(documents);
    let actor = docs.owner();
    let request = form(DocType::Outro, &[LinkTarget::Title(title.id())]);
    let permit = usecase.authorize(&actor, request.clone()).await.unwrap();

    let result = usecase.handle(&actor, permit, body(pdf("answer"))).await;

    assert!(result.is_err());
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM finance.document_versions")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(
        docs.kit.storage.keys(),
        [format!("finance/{}/{}", docs.company_id(), ids[0])]
    );

    let usecase = CreateDocumentUseCase::new(docs.documents());
    let permit = usecase.authorize(&actor, request).await.unwrap();
    let (answer, created, _) = saved(
        usecase
            .handle(&actor, permit, body(pdf("answer")))
            .await
            .unwrap(),
    );
    assert!(!created, "the same key answers what was saved");
    assert_eq!(answer.view.current.id, ids[0]);
    assert_eq!(versions(&pool).await, 1);
    assert!(holds(&docs, &pdf("answer")));
}

#[sqlx::test(migrations = false)]
async fn a_lost_answer_after_an_attachment_was_saved_keeps_its_file(pool: PgPool) {
    let http = Http::new(&pool).await;
    let contract_id = http.contract().await;
    let mut documents = http.docs.documents();
    documents.repositories.contract_attachments = Arc::new(LostAttachmentAnswer(
        documents.repositories.contract_attachments.clone(),
    ));
    let usecase = SendContractAttachmentUseCase::new(
        documents.repositories,
        documents.ports,
        documents.file_storage,
    );
    let permit = usecase.authorize(&http.actor, contract_id).await.unwrap();

    let result = usecase
        .handle(
            &http.actor,
            SendContractAttachmentRequest {
                permit,
                body: body(pdf("lost")),
                original_name: Default::default(),
            },
        )
        .await;

    assert!(result.is_err());
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.contract_attachments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(saved, 1);
    assert!(http.holds(&pdf("lost")));

    let target = Target {
        uri: format!("/contracts/{contract_id}/attachments"),
        parts: Vec::new(),
    };
    let (status, _) = http.send_file(&target, &pdf("lost")).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the same bytes answer what was saved"
    );
    assert_eq!(rows(&mut pool.acquire().await.unwrap()).await, 1);
    assert!(http.holds(&pdf("lost")));
}

fn holds(docs: &Docs, bytes: &[u8]) -> bool {
    let storage = &docs.kit.storage;
    storage
        .keys()
        .iter()
        .any(|key| storage.object(key).as_deref() == Some(bytes))
}

async fn versions(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM finance.document_versions")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_lost_answer_after_a_document_was_saved_keeps_its_file(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let mut documents = docs.documents();
    documents.repositories.documents =
        Arc::new(LostDocumentAnswer(documents.repositories.documents.clone()));
    let usecase = CreateDocumentUseCase::new(documents);
    let actor = docs.owner();
    let request = form(DocType::Outro, &[LinkTarget::Title(title.id())]);
    let permit = usecase.authorize(&actor, request.clone()).await.unwrap();

    let result = usecase.handle(&actor, permit, body(pdf("lost"))).await;

    assert!(result.is_err());
    assert_eq!(versions(&pool).await, 1);
    assert!(holds(&docs, &pdf("lost")));

    let usecase = CreateDocumentUseCase::new(docs.documents());
    let permit = usecase.authorize(&actor, request).await.unwrap();
    let (answer, created, _) = saved(
        usecase
            .handle(&actor, permit, body(pdf("lost")))
            .await
            .unwrap(),
    );
    assert!(!created, "the same key answers what was saved");
    assert_eq!(versions(&pool).await, 1);
    assert_eq!(answer.view.current.size_bytes, pdf("lost").len() as i64);
    assert!(holds(&docs, &pdf("lost")));
}

#[sqlx::test(migrations = false)]
async fn a_lost_answer_after_a_replace_was_saved_keeps_its_file(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let document = docs
        .attach(
            form(DocType::Outro, &[LinkTarget::Title(title.id())]),
            pdf("first"),
        )
        .await;
    let mut documents = docs.documents();
    documents.repositories.documents =
        Arc::new(LostDocumentAnswer(documents.repositories.documents.clone()));
    let usecase = ReplaceDocumentUseCase::new(documents);
    let actor = docs.owner();
    let permit = usecase
        .authorize(&actor, document.view.document.id())
        .await
        .unwrap();

    let key = Uuid::now_v7();
    let request = || ReplaceForm {
        captured_at: None,
        original_name: None,
        idempotency_key: key,
        confirm_unverified_signature: false,
    };
    let result = usecase
        .handle(&actor, permit, request(), body(pdf("second")))
        .await;

    assert!(result.is_err());
    assert_eq!(versions(&pool).await, 2);
    assert!(holds(&docs, &pdf("second")));

    let usecase = ReplaceDocumentUseCase::new(docs.documents());
    let permit = usecase
        .authorize(&actor, document.view.document.id())
        .await
        .unwrap();
    let answer = usecase
        .handle(&actor, permit, request(), body(pdf("second")))
        .await
        .unwrap();
    assert_eq!(answer.view.current.number, 2);
    assert_eq!(versions(&pool).await, 2);
    assert!(holds(&docs, &pdf("second")));
}

#[sqlx::test(migrations = false)]
async fn a_link_refused_after_the_upgrade_was_saved_keeps_the_new_file(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (first, second) = (docs.title().await, docs.title().await);
    docs.attach(
        CreateForm {
            fields: fields(&[("access_key", NF_KEY)]),
            ..form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())])
        },
        pdf("typed"),
    )
    .await;
    docs.nfe.set(Check::Verified, "digest");
    let usecase = CreateDocumentUseCase::new(docs.documents());
    let actor = docs.owner();
    let permit = usecase
        .authorize(
            &actor,
            CreateForm {
                upgrade_existing: true,
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
            },
        )
        .await
        .unwrap();
    for number in 0..10 {
        docs.attach(
            form(DocType::Outro, &[LinkTarget::Title(second.id())]),
            pdf(&format!("full {number}")),
        )
        .await;
    }

    let result = usecase.handle(&actor, permit, body(xml("upgrade"))).await;

    assert!(result.is_err());
    assert_eq!(docs.audits("finance.document.replace").await, 1);
    assert!(holds(&docs, &xml("upgrade")));
}
