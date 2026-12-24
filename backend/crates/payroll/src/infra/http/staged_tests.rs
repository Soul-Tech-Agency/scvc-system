use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::Utc;
use sha2::{Digest, Sha256};
use shared_kernel::Actor;
use shared_kernel::storage::{
    InMemoryStagedUploads, MediaType, StagedContent, StagedUploadState, UploadPrecheck,
};
use sqlx::PgPool;
use uuid::Uuid;

use super::qa_http_tests::{Env, Reply, T0, full, record_october, req, send};
use super::{Ports, routes, run_document_precheck, usecases};
use crate::application::ports::clock::FixedClock;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::usecases::document::precheck::RUN_DOCUMENT;
use crate::application::usecases::fixtures::minimal_pdf;
use crate::application::usecases::sha256_hex;
use crate::enterprise::entities::document::{Document, NewDocument};
use crate::enterprise::entities::run_document::RunDocument;
use crate::enterprise::value_objects::kinds::DocumentPurpose;
use crate::infra::database::document_repository::PgDocumentRepository;
use crate::infra::database::testing::action;

const BOUNDARY: &str = "stagedboundary";

struct Staged {
    env: Env,
    router: Router,
    uploads: Arc<InMemoryStagedUploads>,
    actor: Actor,
    run: String,
}

fn form(uri: &str, fields: &[(&str, &[u8])]) -> Request<Body> {
    let mut body = Vec::new();
    for (name, value) in fields {
        let file_name = if *name == "file" {
            "; filename=\"a.pdf\""
        } else {
            ""
        };
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"{file_name}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(value);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .unwrap()
}

impl Staged {
    async fn new(pool: PgPool) -> Self {
        let env = Env::new(pool).await;
        let uploads = Arc::new(InMemoryStagedUploads::default());
        let router = routes(Arc::new(usecases(
            env.pool.clone(),
            Ports {
                companies: env.directories.clone(),
                employees: env.directories.clone(),
                partners: env.directories.clone(),
                fields: env.directories.clone(),
                finance: env.directories.clone(),
                storage: env.storage.clone(),
            },
            uploads.clone(),
            Arc::new(FixedClock(T0.parse().unwrap())),
        )));
        let run = record_october(&env, &router, env.a).await;
        let actor = full(env.a);
        Self {
            env,
            router,
            uploads,
            actor,
            run,
        }
    }

    fn uri(&self) -> String {
        format!("/payroll/runs/{}/documents", self.run)
    }

    async fn stage(&self, actor: &Actor, bytes: &[u8]) -> String {
        let target = run_document_precheck(self.env.pool.clone())
            .check(
                actor,
                &serde_json::json!({ "run_id": self.run }),
                bytes.len() as u64,
            )
            .await
            .unwrap();
        self.uploads
            .stage(
                actor,
                StagedContent {
                    purpose: RUN_DOCUMENT,
                    target,
                    media_type: MediaType::Pdf,
                    sha256: Sha256::digest(bytes).into(),
                    bytes: bytes.to_vec(),
                },
            )
            .to_string()
    }

    async fn post(&self, fields: &[(&str, &[u8])]) -> Reply {
        send(
            &self.router,
            Some(self.actor.clone()),
            form(&self.uri(), fields),
        )
        .await
    }

    async fn reports(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM payroll.documents WHERE purpose = 'accountant_report'",
        )
        .fetch_one(&self.env.pool)
        .await
        .unwrap()
    }

    fn report_objects(&self, bytes: &[u8]) -> usize {
        self.env
            .storage
            .keys()
            .iter()
            .filter(|key| self.env.storage.object(key).as_deref() == Some(bytes))
            .count()
    }
}

#[sqlx::test(migrations = false)]
async fn a_file_sent_in_parts_is_attached_once_and_the_same_bytes_answer_200(pool: PgPool) {
    let staged = Staged::new(pool).await;
    let pdf = minimal_pdf();
    let first = staged.stage(&staged.actor, &pdf).await;

    let created = staged
        .post(&[
            ("upload_id", first.as_bytes()),
            ("file_name", "relatório.pdf".as_bytes()),
            ("document_date", b"2026-10-15"),
        ])
        .await;

    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
    assert_eq!(created.json()["data"]["retain_until"], "2031-10-15");
    let document = created.json()["data"]["document_id"].clone();
    let file = send(
        &staged.router,
        Some(staged.actor.clone()),
        req(
            Method::GET,
            &format!("/payroll/documents/{}/file", document.as_str().unwrap()),
            None,
        ),
    )
    .await;
    assert_eq!(file.bytes, pdf);

    let second = staged.stage(&staged.actor, &pdf).await;
    let repeated = staged.post(&[("upload_id", second.as_bytes())]).await;

    assert_eq!(repeated.status, StatusCode::OK, "{}", repeated.text());
    assert_eq!(repeated.json(), created.json());
    assert_eq!(staged.reports().await, 1);
    assert_eq!(staged.report_objects(&pdf), 1);
    for id in [first, second] {
        assert_eq!(
            staged.uploads.state(id.parse().unwrap()),
            Some(StagedUploadState::Settled)
        );
    }
    let gone = staged.post(&[("upload_id", b"nope")]).await;
    assert_eq!(gone.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(gone.json()["error"]["field"], "upload_id");
}

#[sqlx::test(migrations = false)]
async fn exactly_one_of_the_file_and_the_upload_is_taken(pool: PgPool) {
    let staged = Staged::new(pool).await;
    let pdf = minimal_pdf();
    let id = staged.stage(&staged.actor, &pdf).await;

    for fields in [
        vec![("file", pdf.as_slice()), ("upload_id", id.as_bytes())],
        vec![("document_date", b"2026-10-15".as_slice())],
        vec![("file_name", b"a.pdf".as_slice())],
        vec![],
    ] {
        let refused = staged.post(&fields).await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            refused.text()
        );
        assert_eq!(refused.json()["error"]["field"], "file");
    }
    for name in ["", "  ", "pasta/", "\u{200b}"] {
        let refused = staged
            .post(&[("upload_id", id.as_bytes()), ("file_name", name.as_bytes())])
            .await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY, "{name:?}");
        assert_eq!(refused.json()["error"]["field"], "file_name", "{name:?}");
    }
    let stray = staged
        .post(&[("file", &pdf), ("file_name", b"a.pdf")])
        .await;
    assert_eq!(stray.status, StatusCode::BAD_REQUEST);

    assert_eq!(staged.reports().await, 0);
    assert_eq!(
        staged.uploads.state(id.parse().unwrap()),
        Some(StagedUploadState::Complete)
    );
}

#[sqlx::test(migrations = false)]
async fn each_claim_refusal_answers_its_status(pool: PgPool) {
    let staged = Staged::new(pool).await;
    let pdf = minimal_pdf();
    let id = staged.stage(&staged.actor, &pdf).await;
    let foreign = staged.stage(&full(staged.env.a), &pdf).await;

    let unknown = staged.post(&[("upload_id", foreign.as_bytes())]).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.json()["error"]["field"], "upload_id");
    let other_company = send(
        &staged.router,
        Some(full(staged.env.b)),
        form(&staged.uri(), &[("upload_id", id.as_bytes())]),
    )
    .await;
    assert_eq!(other_company.status, StatusCode::NOT_FOUND);
    for (state, status, code) in [
        (
            StagedUploadState::Open,
            StatusCode::CONFLICT,
            "upload_incomplete",
        ),
        (
            StagedUploadState::Claimed,
            StatusCode::CONFLICT,
            "upload_in_use",
        ),
        (
            StagedUploadState::Settled,
            StatusCode::GONE,
            "upload_expired",
        ),
    ] {
        staged.uploads.set_state(id.parse().unwrap(), state);
        let refused = staged.post(&[("upload_id", id.as_bytes())]).await;
        assert_eq!(refused.status, status, "{code}");
        assert_eq!(refused.json()["error"]["code"], code);
    }
    let without_staging = send(
        &staged.env.router_at(T0),
        Some(staged.actor.clone()),
        form(&staged.uri(), &[("upload_id", id.as_bytes())]),
    )
    .await;
    assert_eq!(without_staging.status, StatusCode::NOT_FOUND);
    assert_eq!(staged.reports().await, 0);
}

#[sqlx::test(migrations = false)]
async fn two_requests_at_the_same_time_attach_the_file_once(pool: PgPool) {
    let staged = Staged::new(pool.clone()).await;
    let pdf = minimal_pdf();
    let one = staged.stage(&staged.actor, &pdf).await;
    let two = staged.stage(&staged.actor, &pdf).await;
    let (first_fields, second_fields) = (
        [("upload_id", one.as_bytes())],
        [("upload_id", two.as_bytes())],
    );

    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM payroll.runs WHERE id = $1::uuid FOR NO KEY UPDATE")
        .bind(&staged.run)
        .execute(&mut *holder)
        .await
        .unwrap();
    let release_when_both_are_stored = async {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while staged.report_objects(&pdf) < 2 {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("both files are stored while the run is locked");
        holder.rollback().await.unwrap();
    };

    let (first, second, ()) = tokio::join!(
        staged.post(&first_fields),
        staged.post(&second_fields),
        release_when_both_are_stored
    );

    let mut statuses = [first.status, second.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(first.json(), second.json());
    assert_eq!(staged.reports().await, 1);
    assert_eq!(staged.report_objects(&pdf), 1);
}

#[sqlx::test(migrations = false)]
async fn the_runs_lock_decides_which_of_two_equal_files_is_attached(pool: PgPool) {
    let staged = Staged::new(pool.clone()).await;
    let company_id = staged.env.a;
    let run_id: Uuid = staged.run.parse().unwrap();
    let report = || {
        let document = Document::new(NewDocument {
            company_id,
            purpose: DocumentPurpose::AccountantReport,
            media_type: "application/pdf",
            size_bytes: 3,
            sha256: &sha256_hex(b"pdf"),
            document_date: None,
            uploaded_by: Uuid::now_v7(),
            now: Utc::now(),
        })
        .unwrap();
        let link = RunDocument::new(
            company_id,
            run_id,
            document.id(),
            Uuid::now_v7(),
            Utc::now(),
        );
        (document, link)
    };
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM payroll.runs WHERE id = $1 FOR NO KEY UPDATE")
        .bind(run_id)
        .execute(&mut *holder)
        .await
        .unwrap();
    let tasks: Vec<_> = (0..2)
        .map(|_| {
            let (document, link) = report();
            let repository = PgDocumentRepository::new(pool.clone());
            tokio::spawn(async move {
                let attached = repository
                    .attach_once(&document, &link, &action(run_id))
                    .await
                    .unwrap();
                (document.id(), attached.map(|(_, document)| document.id()))
            })
        })
        .collect();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(tasks.iter().all(|task| !task.is_finished()));

    holder.rollback().await.unwrap();

    let mut answers = Vec::new();
    for task in tasks {
        answers.push(task.await.unwrap());
    }
    let winner = answers
        .iter()
        .find(|(_, found)| found.is_none())
        .map(|(id, _)| *id)
        .unwrap();
    assert_eq!(
        answers
            .iter()
            .filter(|(_, found)| *found == Some(winner))
            .count(),
        1
    );
    assert_eq!(staged.reports().await, 1);

    sqlx::query("UPDATE payroll.documents SET purged_at = now() WHERE id = $1")
        .bind(winner)
        .execute(&pool)
        .await
        .unwrap();
    let (document, link) = report();
    let again = PgDocumentRepository::new(pool)
        .attach_once(&document, &link, &action(run_id))
        .await
        .unwrap();
    assert!(again.is_none(), "a purged file is not an answer");
}
