use std::sync::Arc;

use chrono::NaiveDate;
use futures_util::StreamExt;
use shared_kernel::storage::{ByteStream, FileStorage, MediaType, StagedUploads};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::claimed::Claimed;
use super::precheck::{RUN_DOCUMENT, run_document_key};
use super::unsaved::{Record, Unsaved};
use super::{ACCOUNTANT_REPORT, attachable_run, check_report, new_report, report_date};
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::{sha256_hex, single_chunk};
use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run::Run;
use crate::enterprise::entities::run_document::RunDocument;

pub struct AttachStagedRunDocumentRequest {
    pub run_id: Uuid,
    pub document_date: Option<NaiveDate>,
    pub upload_id: Uuid,
}

pub struct AttachStagedRunDocumentResponse {
    pub data: (RunDocument, Document),
    pub already_attached: bool,
}

pub struct AttachStagedRunDocumentUseCase {
    run_repository: Arc<dyn RunRepository>,
    document_repository: Arc<dyn DocumentRepository>,
    storage: Arc<dyn FileStorage>,
    uploads: Arc<dyn StagedUploads>,
    clock: Arc<dyn Clock>,
}

impl AttachStagedRunDocumentUseCase {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        document_repository: Arc<dyn DocumentRepository>,
        storage: Arc<dyn FileStorage>,
        uploads: Arc<dyn StagedUploads>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            run_repository,
            document_repository,
            storage,
            uploads,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AttachStagedRunDocumentRequest,
    ) -> Result<AttachStagedRunDocumentResponse, UseCaseError> {
        let run = attachable_run(&*self.run_repository, actor, request.run_id).await?;
        let document_date = report_date(&run, request.document_date, self.clock.today())?;
        let staged = self
            .uploads
            .claim(
                actor,
                request.upload_id,
                RUN_DOCUMENT,
                &run_document_key(run.id()),
            )
            .await?;
        let claimed = Claimed::new(self.uploads.clone(), staged.claim);
        let answer = self
            .attach(actor, &run, document_date, staged.body, &claimed)
            .await;
        match &answer {
            Ok(response) => claimed.settle(response.data.1.id()).await,
            Err(_) => claimed.release().await,
        }
        answer
    }

    async fn attach(
        &self,
        actor: &Actor,
        run: &Run,
        document_date: Option<NaiveDate>,
        body: ByteStream,
        claimed: &Arc<Claimed>,
    ) -> Result<AttachStagedRunDocumentResponse, UseCaseError> {
        let bytes = read_report(body).await?;
        let media = check_report(&bytes)?;
        if let Some(data) = self.attached(run, &sha256_hex(&bytes)).await? {
            return Ok(AttachStagedRunDocumentResponse {
                data,
                already_attached: true,
            });
        }
        let report = new_report(actor, run, media, &bytes, document_date, self.clock.now())?;
        claimed.attaching(report.document.id());
        let unsaved = Unsaved::new(
            Record::RunDocument {
                repository: self.document_repository.clone(),
                run_id: run.id(),
            },
            self.storage.clone(),
            &report.document,
            Some(claimed.clone()),
        );
        let key = report.document.storage_key();
        if let Err(error) = self.storage.put(&key, single_chunk(bytes)).await {
            unsaved.discard().await;
            return Err(error);
        }
        match self
            .document_repository
            .attach_once(&report.document, &report.link, &report.action)
            .await
        {
            Ok(None) => unsaved.saved(),
            Ok(Some(data)) => {
                unsaved.discard().await;
                return Ok(AttachStagedRunDocumentResponse {
                    data,
                    already_attached: true,
                });
            }
            Err(error) => {
                if !unsaved.confirm().await {
                    return Err(error.into());
                }
                tracing::warn!(
                    document_id = %report.document.id(),
                    %error,
                    "payroll document attached by a commit that answered an error"
                );
            }
        }
        Ok(AttachStagedRunDocumentResponse {
            data: (report.link, report.document),
            already_attached: false,
        })
    }

    async fn attached(
        &self,
        run: &Run,
        sha256: &str,
    ) -> Result<Option<(RunDocument, Document)>, UseCaseError> {
        Ok(self
            .document_repository
            .run_documents(run.company_id(), run.id())
            .await?
            .into_iter()
            .find(|(_, document)| document.sha256() == sha256 && document.purged_at().is_none()))
    }
}

async fn read_report(mut body: ByteStream) -> Result<Vec<u8>, UseCaseError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        ACCOUNTANT_REPORT.check_size(MediaType::Pdf, (bytes.len() + chunk.len()) as u64)?;
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};
    use shared_kernel::storage::{
        InMemoryFileStorage, InMemoryStagedUploads, StagedContent, StagedUploadState,
        UploadPurpose, UploadTargetKey,
    };

    use super::*;
    use crate::application::ports::clock::FixedClock;
    use crate::application::repositories::fakes::store::{AttachFailure, FakeStore};
    use crate::application::usecases::document::detach::{
        DetachRunDocumentRequest, DetachRunDocumentUseCase,
    };
    use crate::application::usecases::fixtures::october::october_run;
    use crate::application::usecases::fixtures::{
        World, conflict_code, folha, forbidden, interrupted, invalid_field, member, minimal_pdf,
        rule_code,
    };

    const LIMIT: usize = 20 * 1024 * 1024;

    struct Scene {
        actor: Actor,
        run_id: Uuid,
        store: Arc<FakeStore>,
        storage: Arc<InMemoryFileStorage>,
        uploads: Arc<InMemoryStagedUploads>,
        usecase: AttachStagedRunDocumentUseCase,
    }

    impl Scene {
        async fn new() -> Self {
            let mut world = World::farm();
            let run_id = october_run(&mut world).await;
            let storage = Arc::new(InMemoryFileStorage::default());
            let uploads = Arc::new(InMemoryStagedUploads::default());
            Self {
                actor: folha(world.company_id),
                run_id,
                store: world.store.clone(),
                usecase: AttachStagedRunDocumentUseCase::new(
                    world.store.clone(),
                    world.store.clone(),
                    storage.clone(),
                    uploads.clone(),
                    Arc::new(FixedClock("2026-11-06T12:00:00Z".parse().unwrap())),
                ),
                storage,
                uploads,
            }
        }

        fn stage_for(
            &self,
            actor: &Actor,
            purpose: UploadPurpose,
            target: UploadTargetKey,
            bytes: &[u8],
        ) -> Uuid {
            self.uploads.stage(
                actor,
                StagedContent {
                    purpose,
                    target,
                    media_type: MediaType::Pdf,
                    sha256: Sha256::digest(bytes).into(),
                    bytes: bytes.to_vec(),
                },
            )
        }

        fn stage(&self, bytes: &[u8]) -> Uuid {
            self.stage_for(
                &self.actor,
                RUN_DOCUMENT,
                run_document_key(self.run_id),
                bytes,
            )
        }

        async fn attach_as(
            &self,
            actor: &Actor,
            upload_id: Uuid,
        ) -> Result<((RunDocument, Document), bool), UseCaseError> {
            self.usecase
                .handle(
                    actor,
                    AttachStagedRunDocumentRequest {
                        run_id: self.run_id,
                        document_date: None,
                        upload_id,
                    },
                )
                .await
                .map(|response| (response.data, response.already_attached))
        }

        async fn attach(
            &self,
            upload_id: Uuid,
        ) -> Result<((RunDocument, Document), bool), UseCaseError> {
            self.attach_as(&self.actor, upload_id).await
        }

        fn documents(&self) -> usize {
            self.store.documents.lock().unwrap().len()
        }

        fn fail(&self, failure: Option<AttachFailure>) {
            *self.store.attach_failure.lock().unwrap() = failure;
        }

        fn assert_untouched(&self) {
            assert_eq!(self.documents(), 0);
            assert!(self.storage.keys().is_empty());
        }
    }

    #[tokio::test]
    async fn attaches_the_staged_bytes_as_the_single_request_does_and_settles() {
        let scene = Scene::new().await;
        let pdf = [minimal_pdf(), vec![b'0'; 5000]].concat();
        let upload_id = scene.stage(&pdf);

        let ((link, document), already) = scene.attach(upload_id).await.unwrap();

        assert!(!already);
        assert_eq!(link.run_id(), scene.run_id);
        assert_eq!(document.media_type(), "application/pdf");
        assert_eq!(document.size_bytes(), pdf.len() as i64);
        assert_eq!(document.sha256(), sha256_hex(&pdf));
        assert_eq!(
            document.document_date(),
            Some("2026-10-31".parse().unwrap())
        );
        assert_eq!(scene.storage.object(&document.storage_key()), Some(pdf));
        assert_eq!(
            scene.store.action_names().last().unwrap(),
            "payroll.run.document_attach"
        );
        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Settled)
        );
    }

    #[tokio::test]
    async fn the_digest_is_of_the_bytes_read_not_the_declared_one() {
        let scene = Scene::new().await;
        let upload_id = scene.uploads.stage(
            &scene.actor,
            StagedContent {
                purpose: RUN_DOCUMENT,
                target: run_document_key(scene.run_id),
                media_type: MediaType::Pdf,
                sha256: [9; 32],
                bytes: minimal_pdf(),
            },
        );

        let ((_, document), _) = scene.attach(upload_id).await.unwrap();

        assert_eq!(document.sha256(), sha256_hex(&minimal_pdf()));
    }

    #[tokio::test]
    async fn the_checks_before_the_body_run_before_the_claim() {
        let scene = Scene::new().await;
        let upload_id = scene.stage(&minimal_pdf());
        let company_id = scene.actor.company_id();

        for (granted, missing) in [
            ("payroll:read", "payroll:create"),
            ("payroll:create", "payroll:read"),
        ] {
            let refused = scene
                .attach_as(&member(company_id, &[granted]), upload_id)
                .await;
            assert_eq!(forbidden(refused), missing);
        }
        assert!(matches!(
            scene.attach_as(&folha(Uuid::now_v7()), upload_id).await,
            Err(UseCaseError::NotFound("payroll_run"))
        ));
        for (run_id, date) in [
            (scene.run_id, "2026-09-30"),
            (scene.run_id, "2026-11-07"),
            (Uuid::now_v7(), "2026-10-31"),
        ] {
            let refused = scene
                .usecase
                .handle(
                    &scene.actor,
                    AttachStagedRunDocumentRequest {
                        run_id,
                        document_date: Some(date.parse().unwrap()),
                        upload_id,
                    },
                )
                .await
                .map(|response| response.already_attached);
            if run_id == scene.run_id {
                assert_eq!(invalid_field(refused), "document_date");
            } else {
                assert!(matches!(
                    refused,
                    Err(UseCaseError::NotFound("payroll_run"))
                ));
            }
        }

        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Complete)
        );
        scene.assert_untouched();
    }

    #[tokio::test]
    async fn every_refused_claim_attaches_nothing() {
        let scene = Scene::new().await;
        let pdf = minimal_pdf();
        let key = run_document_key(scene.run_id);
        let company_id = scene.actor.company_id();

        for upload_id in [
            Uuid::now_v7(),
            scene.stage_for(&folha(company_id), RUN_DOCUMENT, key, &pdf),
            scene.stage_for(&folha(Uuid::now_v7()), RUN_DOCUMENT, key, &pdf),
        ] {
            assert!(matches!(
                scene.attach(upload_id).await,
                Err(UseCaseError::Detailed(detailed))
                    if detailed.code == "not_found"
                        && detailed.field.as_deref() == Some("upload_id")
            ));
        }
        for upload_id in [
            scene.stage_for(&scene.actor, UploadPurpose::FinanceDocument, key, &pdf),
            scene.stage_for(
                &scene.actor,
                RUN_DOCUMENT,
                run_document_key(Uuid::now_v7()),
                &pdf,
            ),
        ] {
            assert_eq!(invalid_field(scene.attach(upload_id).await), "upload_id");
        }
        let upload_id = scene.stage(&pdf);
        for (state, code) in [
            (StagedUploadState::Open, "upload_incomplete"),
            (StagedUploadState::Claimed, "upload_in_use"),
        ] {
            scene.uploads.set_state(upload_id, state);
            assert_eq!(conflict_code(scene.attach(upload_id).await), code);
        }
        for state in [
            StagedUploadState::Settled,
            StagedUploadState::Expired,
            StagedUploadState::Canceled,
            StagedUploadState::Failed,
        ] {
            scene.uploads.set_state(upload_id, state);
            assert!(matches!(
                scene.attach(upload_id).await,
                Err(UseCaseError::Detailed(detailed)) if detailed.code == "upload_expired"
            ));
        }
        let assistant = scene
            .actor
            .clone()
            .with_assistant_connection(Uuid::now_v7());
        assert_eq!(
            forbidden(scene.attach_as(&assistant, scene.stage(&pdf)).await),
            "user"
        );
        scene.assert_untouched();
    }

    #[tokio::test]
    async fn a_file_the_route_refuses_is_released_and_never_stored() {
        let scene = Scene::new().await;
        let mut over = minimal_pdf();
        over.resize(LIMIT + 1, b'0');

        for bytes in [b"just text".to_vec(), Vec::new(), over] {
            let upload_id = scene.stage(&bytes);
            assert_eq!(invalid_field(scene.attach(upload_id).await), "file");
            assert_eq!(
                scene.uploads.state(upload_id),
                Some(StagedUploadState::Complete)
            );
        }
        scene.assert_untouched();

        let mut largest = minimal_pdf();
        largest.resize(LIMIT, b'0');
        assert!(scene.attach(scene.stage(&largest)).await.is_ok());
    }

    #[tokio::test]
    async fn bytes_that_do_not_match_are_never_stored() {
        let scene = Scene::new().await;
        let upload_id = scene.stage(&minimal_pdf());
        scene.uploads.corrupt(upload_id);

        assert_eq!(rule_code(scene.attach(upload_id).await), "upload_corrupt");

        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Failed)
        );
        scene.assert_untouched();
    }

    #[tokio::test]
    async fn a_retry_after_a_lost_settle_answers_the_document_already_attached() {
        let scene = Scene::new().await;
        let upload_id = scene.stage(&minimal_pdf());
        scene.uploads.fail_settles(true);
        let ((_, first), already) = scene.attach(upload_id).await.unwrap();
        assert!(!already);
        assert_eq!(
            conflict_code(scene.attach(upload_id).await),
            "upload_in_use"
        );
        scene.uploads.run_out_lease(upload_id);
        scene.uploads.fail_settles(false);
        let actions = scene.store.action_names().len();

        let ((_, second), already) = scene.attach(upload_id).await.unwrap();

        assert!(already);
        assert_eq!(second, first);
        assert_eq!(scene.documents(), 1);
        assert_eq!(scene.storage.keys(), [first.storage_key()]);
        assert!(scene.storage.deleted().is_empty());
        assert_eq!(scene.store.action_names().len(), actions);
        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Settled)
        );
    }

    #[tokio::test]
    async fn the_same_bytes_attach_again_after_a_detach_and_other_bytes_always_do() {
        let scene = Scene::new().await;
        let ((_, first), _) = scene.attach(scene.stage(&minimal_pdf())).await.unwrap();
        let other = [minimal_pdf(), b"%other".to_vec()].concat();
        assert!(!scene.attach(scene.stage(&other)).await.unwrap().1);
        DetachRunDocumentUseCase::new(scene.store.clone())
            .handle(
                &scene.actor,
                DetachRunDocumentRequest {
                    run_id: scene.run_id,
                    document_id: first.id(),
                },
            )
            .await
            .unwrap();

        let ((_, again), already) = scene.attach(scene.stage(&minimal_pdf())).await.unwrap();

        assert!(!already);
        assert_ne!(again.id(), first.id());
    }

    #[tokio::test]
    async fn a_failure_before_the_commit_deletes_the_object_and_releases() {
        let scene = Scene::new().await;
        let upload_id = scene.stage(&minimal_pdf());

        scene.storage.fail_puts(true);
        assert!(scene.attach(upload_id).await.is_err());
        scene.storage.fail_puts(false);
        scene.fail(Some(AttachFailure::BeforeCommit));
        assert!(scene.attach(upload_id).await.is_err());

        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Complete)
        );
        scene.assert_untouched();
        scene.fail(None);
        assert!(!scene.attach(upload_id).await.unwrap().1);
    }

    #[tokio::test]
    async fn a_commit_that_answered_an_error_never_loses_its_file() {
        let scene = Scene::new().await;
        let upload_id = scene.stage(&minimal_pdf());
        scene.fail(Some(AttachFailure::AfterCommit));

        let ((_, document), already) = scene.attach(upload_id).await.unwrap();

        assert!(!already);
        assert!(scene.storage.object(&document.storage_key()).is_some());
        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Settled)
        );

        let other = [minimal_pdf(), b"%other".to_vec()].concat();
        let upload_id = scene.stage(&other);
        scene.fail(Some(AttachFailure::Unreachable));
        assert!(scene.attach(upload_id).await.is_err());
        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Complete)
        );
        scene.fail(None);

        let ((_, document), already) = scene.attach(upload_id).await.unwrap();

        assert!(already);
        assert_eq!(scene.storage.object(&document.storage_key()), Some(other));
    }

    #[tokio::test]
    async fn a_failing_release_keeps_the_first_error() {
        let scene = Scene::new().await;
        let upload_id = scene.stage(b"just text");
        scene.uploads.fail_releases(true);

        assert_eq!(invalid_field(scene.attach(upload_id).await), "file");
        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Claimed)
        );
    }

    #[tokio::test]
    async fn an_interrupted_request_leaves_only_a_file_with_a_record() {
        for (failure, recorded) in [
            (AttachFailure::HangsBeforeCommit, 0),
            (AttachFailure::HangsAfterCommit, 1),
        ] {
            let scene = Scene::new().await;
            let upload_id = scene.stage(&minimal_pdf());
            scene.fail(Some(failure));

            interrupted(scene.attach(upload_id)).await;

            assert_eq!(scene.documents(), recorded);
            assert_eq!(scene.storage.keys().len(), recorded);
            assert_eq!(
                scene.uploads.state(upload_id),
                Some(StagedUploadState::Complete)
            );
            scene.fail(None);
            assert_eq!(scene.attach(upload_id).await.unwrap().1, recorded == 1);
            assert_eq!(scene.storage.keys().len(), 1);
        }
    }

    /// Storage that never answers a `put`, and holds each `delete` until told.
    #[derive(Default)]
    struct SlowStorage {
        put_hangs: bool,
        delete_may_end: tokio::sync::Notify,
    }

    #[async_trait::async_trait]
    impl FileStorage for SlowStorage {
        async fn put(&self, _key: &str, _body: ByteStream) -> Result<(), UseCaseError> {
            if self.put_hangs {
                std::future::pending::<()>().await;
            }
            Ok(())
        }

        async fn get(
            &self,
            _key: &str,
        ) -> Result<Option<shared_kernel::storage::StoredFile>, UseCaseError> {
            Ok(None)
        }

        async fn delete(&self, _key: &str) -> Result<(), UseCaseError> {
            self.delete_may_end.notified().await;
            Ok(())
        }

        async fn delete_prefix(&self, _prefix: &str) -> Result<u64, UseCaseError> {
            Ok(0)
        }
    }

    #[tokio::test]
    async fn an_interrupted_upload_is_released_only_after_its_file_is_decided() {
        for put_hangs in [true, false] {
            let mut scene = Scene::new().await;
            let storage = Arc::new(SlowStorage {
                put_hangs,
                ..SlowStorage::default()
            });
            scene.usecase.storage = storage.clone();
            scene.fail(Some(AttachFailure::HangsBeforeCommit));
            let upload_id = scene.stage(&minimal_pdf());

            interrupted(scene.attach(upload_id)).await;
            assert_eq!(
                scene.uploads.state(upload_id),
                Some(StagedUploadState::Claimed)
            );

            storage.delete_may_end.notify_one();
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            assert_eq!(
                scene.uploads.state(upload_id),
                Some(StagedUploadState::Complete)
            );
        }
    }

    #[tokio::test]
    async fn an_upload_interrupted_while_it_is_read_is_released() {
        let scene = Scene::new().await;
        let upload_id = scene.stage(&minimal_pdf());
        scene.fail(Some(AttachFailure::ReadHangs));

        interrupted(scene.attach(upload_id)).await;

        assert_eq!(
            scene.uploads.state(upload_id),
            Some(StagedUploadState::Complete)
        );
        scene.assert_untouched();
    }
}
