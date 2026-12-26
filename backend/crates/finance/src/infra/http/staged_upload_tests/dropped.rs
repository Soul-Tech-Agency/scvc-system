//! A request with `upload_id` dropped midway (the client gone, the timeout) gives the file back
//! by itself, after what it stored was settled: only a crash leaves it to the lease.
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;
use futures_util::StreamExt;
use shared_kernel::storage::{
    InMemoryStagedUploads, StagedClaim, StagedFile, StagedUploadState, StagedUploads,
    UploadPurpose, UploadTargetKey,
};
use shared_kernel::{Actor, UseCaseError};
use sqlx::{Connection, PgConnection, PgPool};
use tokio::sync::Notify;
use uuid::Uuid;

use super::super::unsaved_commit_tests::{gate_commits, hold, rows, settled, wait_for};
use super::super::with_staged_uploads;
use super::{Http, Target, long_pdf, staged_form};

#[derive(Clone, Copy, PartialEq)]
enum Stall {
    Claim,
    Copy,
}

/// Takes the claim, then stops before answering it or in the middle of the file's bytes.
struct Stalled {
    uploads: Arc<InMemoryStagedUploads>,
    at: Stall,
    reached: Arc<Notify>,
    go_on: Arc<Notify>,
}

#[async_trait]
impl StagedUploads for Stalled {
    async fn claim(
        &self,
        actor: &Actor,
        id: Uuid,
        purpose: UploadPurpose,
        target: &UploadTargetKey,
    ) -> Result<StagedFile, UseCaseError> {
        let mut file = self.uploads.claim(actor, id, purpose, target).await?;
        if self.at == Stall::Claim {
            self.reached.notify_one();
            self.go_on.notified().await;
            return Ok(file);
        }
        let reached = self.reached.clone();
        let stopped = futures_util::stream::once(async move {
            reached.notify_one();
            std::future::pending().await
        });
        file.body = file.body.take(2).chain(stopped).boxed();
        Ok(file)
    }

    async fn settle(&self, claim: &StagedClaim) -> Result<(), UseCaseError> {
        self.uploads.settle(claim).await
    }

    async fn release(&self, claim: &StagedClaim) -> Result<(), UseCaseError> {
        self.uploads.release(claim).await
    }
}

async fn given_back(http: &Http, upload: Uuid, uri: &str) {
    for _ in 0..200 {
        if http.uploads.state(upload) == Some(StagedUploadState::Complete) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{uri}: still {:?}", http.uploads.state(upload));
}

async fn dropped_at(pool: &PgPool, at: Stall) {
    let http = Http::new(pool).await;
    for target in http.targets().await {
        let uri = &target.uri;
        let bytes = long_pdf(&format!("dropped {uri}"));
        let upload = http.stage(&target, bytes.clone()).await;
        let before = http.objects();
        let (reached, go_on) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let router = with_staged_uploads(
            http.unwired.clone(),
            Arc::new(Stalled {
                uploads: http.uploads.clone(),
                at,
                reached: reached.clone(),
                go_on: go_on.clone(),
            }),
        );
        let key = Uuid::now_v7();

        let form = staged_form(&target, upload);
        tokio::select! {
            _ = http.post_to(&router, &http.actor, &target, key, form) => {
                panic!("{uri}: answered");
            }
            () = reached.notified() => {}
        }
        go_on.notify_one();
        given_back(&http, upload, uri).await;

        assert_eq!(http.objects(), before, "{uri}");
        let (status, body) = http.send_staged(&target, key, upload).await;
        assert!(status.is_success(), "{uri}: {body}");
        assert!(http.holds(&bytes), "{uri}");
        assert_eq!(http.uploads.state(upload), Some(StagedUploadState::Settled));
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_dropped_during_the_copy_gives_the_file_back(pool: PgPool) {
    dropped_at(&pool, Stall::Copy).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_dropped_while_it_claims_gives_the_file_back(pool: PgPool) {
    dropped_at(&pool, Stall::Claim).await;
}

struct Cut {
    target: Target,
    bytes: Vec<u8>,
    key: Uuid,
    upload: Uuid,
    commit: i32,
}

/// Drops a request while its COMMIT waits at the gate; its claim stays held meanwhile.
async fn cut_in_its_commit(http: &Arc<Http>, admin: &mut PgConnection, target: Target) -> Cut {
    let bytes = long_pdf(&format!("commit {}", target.uri));
    let upload = http.stage(&target, bytes.clone()).await;
    let key = Uuid::now_v7();
    hold(admin, true).await;
    let commit = {
        let request = http.send_staged(&target, key, upload);
        tokio::select! {
            (status, body) = request => panic!("{}: {status} {body}", target.uri),
            pids = wait_for(admin, 1) => pids[0],
        }
    };
    wait_for(admin, 2).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        http.uploads.state(upload),
        Some(StagedUploadState::Claimed),
        "{}: given back before its file was settled",
        target.uri
    );
    Cut {
        target,
        bytes,
        key,
        upload,
        commit,
    }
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

#[sqlx::test(migrations = false)]
async fn a_dropped_request_that_was_saved_is_found_by_its_retry(pool: PgPool) {
    let (http, mut admin, targets) = setup(&pool).await;
    for target in targets {
        let before = rows(&mut admin).await;
        let cut = cut_in_its_commit(&http, &mut admin, target).await;
        let uri = &cut.target.uri;
        hold(&mut admin, false).await;
        settled(&mut admin).await;
        given_back(&http, cut.upload, uri).await;
        assert!(http.holds(&cut.bytes), "{uri}");
        let objects = http.objects();

        let (status, body) = http.send_staged(&cut.target, cut.key, cut.upload).await;

        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        assert_eq!(rows(&mut admin).await, before + 1, "{uri}");
        assert_eq!(http.objects(), objects, "{uri}");
        assert_eq!(
            http.uploads.state(cut.upload),
            Some(StagedUploadState::Settled)
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_dropped_request_that_was_not_saved_is_done_by_its_retry(pool: PgPool) {
    let (http, mut admin, targets) = setup(&pool).await;
    for target in targets {
        let before = rows(&mut admin).await;
        let cut = cut_in_its_commit(&http, &mut admin, target).await;
        let uri = &cut.target.uri;
        sqlx::query("SELECT pg_cancel_backend($1)")
            .bind(cut.commit)
            .execute(&mut admin)
            .await
            .unwrap();
        settled(&mut admin).await;
        hold(&mut admin, false).await;
        given_back(&http, cut.upload, uri).await;
        assert!(!http.holds(&cut.bytes), "{uri}");
        assert_eq!(rows(&mut admin).await, before, "{uri}");

        let (status, body) = http.send_staged(&cut.target, cut.key, cut.upload).await;

        assert!(status.is_success(), "{uri}: {body}");
        assert_eq!(rows(&mut admin).await, before + 1, "{uri}");
        assert!(http.holds(&cut.bytes), "{uri}");
    }
}
