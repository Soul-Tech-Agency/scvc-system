use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{FileStorage, MediaKind, MediaPolicy, MediaType};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::document_json;
use super::unsaved::{Record, Unsaved};
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, require_write, sha256_hex, single_chunk,
};
use crate::enterprise::entities::document::{Document, NewDocument};
use crate::enterprise::entities::run_document::RunDocument;
use crate::enterprise::value_objects::kinds::DocumentPurpose;

pub const ACCOUNTANT_REPORT: MediaPolicy = MediaPolicy {
    kinds: &[MediaKind::Document],
    refused_message: "Envie o relatório do contador em PDF.",
    max_bytes: None,
};

pub struct AttachRunDocumentRequest {
    pub run_id: Uuid,
    pub document_date: Option<NaiveDate>,
    pub bytes: Vec<u8>,
}

pub struct AttachRunDocumentResponse {
    pub data: (RunDocument, Document),
}

pub struct AttachRunDocumentUseCase {
    run_repository: Arc<dyn RunRepository>,
    document_repository: Arc<dyn DocumentRepository>,
    storage: Arc<dyn FileStorage>,
    clock: Arc<dyn Clock>,
}

impl AttachRunDocumentUseCase {
    pub fn new(
        run_repository: Arc<dyn RunRepository>,
        document_repository: Arc<dyn DocumentRepository>,
        storage: Arc<dyn FileStorage>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            run_repository,
            document_repository,
            storage,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AttachRunDocumentRequest,
    ) -> Result<AttachRunDocumentResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let company_id = actor.company_id();
        let run = self
            .run_repository
            .find(company_id, request.run_id)
            .await?
            .ok_or(UseCaseError::NotFound("payroll_run"))?;
        let media = MediaType::sniff_for(&request.bytes, &ACCOUNTANT_REPORT)?;
        ACCOUNTANT_REPORT.check_size(media, request.bytes.len() as u64)?;
        let at = self.clock.now();
        let today = self.clock.today();
        let document_date = request
            .document_date
            .or_else(|| run.competence().last_day().map(|last| last.min(today)));
        if document_date.is_some_and(|date| date < run.competence().first_day() || date > today) {
            return Err(DomainError::Invalid {
                field: "document_date",
                message: "A data do relatório vai do primeiro dia da competência até hoje."
                    .to_string(),
            }
            .into());
        }
        let document = Document::new(NewDocument {
            company_id,
            purpose: DocumentPurpose::AccountantReport,
            media_type: media.mime(),
            size_bytes: request.bytes.len() as u64,
            sha256: &sha256_hex(&request.bytes),
            document_date,
            uploaded_by: actor_id(actor),
            now: at,
        })?;
        let link = RunDocument::new(company_id, run.id(), document.id(), actor_id(actor), at);
        let action = ActionPerformed::new(
            actor,
            "payroll.run.document_attach",
            "payroll_run",
            run.id(),
        )
        .after(document_json(&link, &document))
        .read_permission(AUDIT_READ_PERMISSION);

        let unsaved = Unsaved::new(
            Record::RunDocument {
                repository: self.document_repository.clone(),
                run_id: run.id(),
            },
            self.storage.clone(),
            &document,
        );
        let body = single_chunk(request.bytes);
        if let Err(error) = self.storage.put(&document.storage_key(), body).await {
            unsaved.discard().await;
            return Err(error);
        }
        if let Err(error) = self
            .document_repository
            .attach(&document, &link, &action)
            .await
        {
            if !unsaved.confirm().await {
                return Err(error.into());
            }
            tracing::warn!(
                document_id = %document.id(),
                %error,
                "payroll document attached by a commit that answered an error"
            );
        } else {
            unsaved.saved();
        }
        Ok(AttachRunDocumentResponse {
            data: (link, document),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::repositories::fakes::store::AttachFailure;
    use crate::application::usecases::fixtures::october::{october_run, record_request, seed};
    use crate::application::usecases::fixtures::{
        World, folha, forbidden, interrupted, invalid_field, member, minimal_pdf,
    };
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::farm_2026_10::REPORTED_NET;

    #[tokio::test]
    async fn stores_the_pdf_under_the_company_folder_and_links_it_to_the_run() {
        let mut world = World::farm();
        let october = seed(&mut world);
        let actor = folha(world.company_id);
        let run_id = RecordRunUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.directories(),
        )
        .handle(&actor, record_request(&october, REPORTED_NET))
        .await
        .unwrap()
        .data
        .run
        .id();
        let storage = Arc::new(InMemoryFileStorage::default());
        let usecase = AttachRunDocumentUseCase::new(
            world.store.clone(),
            world.store.clone(),
            storage.clone(),
            Arc::new(crate::application::ports::clock::FixedClock(
                "2026-11-06T12:00:00Z".parse().unwrap(),
            )),
        );
        let request = |bytes: Vec<u8>| AttachRunDocumentRequest {
            run_id,
            document_date: None,
            bytes,
        };

        let response = usecase
            .handle(&actor, request(minimal_pdf()))
            .await
            .unwrap();

        let (link, document) = response.data;
        assert_eq!(link.run_id(), run_id);
        assert_eq!(document.media_type(), "application/pdf");
        assert_eq!(
            document.document_date(),
            Some("2026-10-31".parse().unwrap())
        );
        assert_eq!(storage.object(&document.storage_key()), Some(minimal_pdf()));
        assert!(
            document
                .storage_key()
                .starts_with(&format!("payroll/{}/", world.company_id))
        );
        assert_eq!(
            world.store.action_names().last().unwrap(),
            "payroll.run.document_attach"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(&actor, request(b"just text".to_vec()))
                    .await
                    .map(|r| r.data)
            ),
            "file"
        );
        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["payroll:read"]),
                        request(minimal_pdf())
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:create"
        );
        for date in ["2026-09-30", "2026-11-07"] {
            let mut dated = request(minimal_pdf());
            dated.document_date = Some(date.parse().unwrap());
            assert_eq!(
                invalid_field(usecase.handle(&actor, dated).await.map(|r| r.data)),
                "document_date",
                "{date}"
            );
        }
        let mut today = request(minimal_pdf());
        today.document_date = Some("2026-11-06".parse().unwrap());
        assert!(usecase.handle(&actor, today).await.is_ok());
        assert!(matches!(
            usecase
                .handle(&folha(Uuid::now_v7()), request(minimal_pdf()))
                .await,
            Err(UseCaseError::NotFound("payroll_run"))
        ));
    }

    #[tokio::test]
    async fn an_attach_that_answers_an_error_is_a_success_only_when_its_record_is_there() {
        for (failure, recorded) in [
            (AttachFailure::BeforeCommit, false),
            (AttachFailure::AfterCommit, true),
            (AttachFailure::Unreachable, true),
        ] {
            let mut world = World::farm();
            let run_id = october_run(&mut world).await;
            let storage = Arc::new(InMemoryFileStorage::default());
            let usecase = AttachRunDocumentUseCase::new(
                world.store.clone(),
                world.store.clone(),
                storage.clone(),
                Arc::new(crate::application::ports::clock::FixedClock(
                    "2026-11-06T12:00:00Z".parse().unwrap(),
                )),
            );
            *world.store.attach_failure.lock().unwrap() = Some(failure);

            let answer = usecase
                .handle(
                    &folha(world.company_id),
                    AttachRunDocumentRequest {
                        run_id,
                        document_date: None,
                        bytes: minimal_pdf(),
                    },
                )
                .await;

            match answer {
                Ok(response) => {
                    assert!(failure == AttachFailure::AfterCommit);
                    assert_eq!(
                        world.store.documents.lock().unwrap().as_slice(),
                        [response.data.1]
                    );
                }
                Err(error) => {
                    assert!(failure != AttachFailure::AfterCommit);
                    assert!(matches!(error, UseCaseError::Repository(_)));
                }
            }
            let records: Vec<String> = world
                .store
                .documents
                .lock()
                .unwrap()
                .iter()
                .map(Document::storage_key)
                .collect();
            assert_eq!(records.len(), usize::from(recorded));
            assert_eq!(storage.keys(), records);
        }
    }

    #[tokio::test]
    async fn an_interrupted_request_leaves_only_a_file_with_a_record() {
        for (failure, recorded) in [
            (AttachFailure::HangsBeforeCommit, 0),
            (AttachFailure::HangsAfterCommit, 1),
        ] {
            let mut world = World::farm();
            let run_id = october_run(&mut world).await;
            let storage = Arc::new(InMemoryFileStorage::default());
            let usecase = AttachRunDocumentUseCase::new(
                world.store.clone(),
                world.store.clone(),
                storage.clone(),
                Arc::new(crate::application::ports::clock::FixedClock(
                    "2026-11-06T12:00:00Z".parse().unwrap(),
                )),
            );
            *world.store.attach_failure.lock().unwrap() = Some(failure);
            let actor = folha(world.company_id);
            let request = AttachRunDocumentRequest {
                run_id,
                document_date: None,
                bytes: minimal_pdf(),
            };

            interrupted(usecase.handle(&actor, request)).await;

            assert_eq!(world.store.documents.lock().unwrap().len(), recorded);
            assert_eq!(storage.keys().len(), recorded);
        }
    }
}
