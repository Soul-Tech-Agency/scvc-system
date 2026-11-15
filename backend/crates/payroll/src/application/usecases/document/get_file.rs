use std::sync::Arc;

use shared_kernel::storage::{FileStorage, StoredFile};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::enterprise::entities::document::Document;

pub struct GetDocumentFileRequest {
    pub id: Uuid,
}

pub struct GetDocumentFileResponse {
    pub data: Document,
    pub file: StoredFile,
}

pub struct GetDocumentFileUseCase {
    document_repository: Arc<dyn DocumentRepository>,
    storage: Arc<dyn FileStorage>,
}

impl GetDocumentFileUseCase {
    pub fn new(
        document_repository: Arc<dyn DocumentRepository>,
        storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            document_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDocumentFileRequest,
    ) -> Result<GetDocumentFileResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;

        let document = self
            .document_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("document"))?;
        if document.purged_at().is_some() {
            return Err(DomainError::Rule {
                code: "document_purged",
                message: "Arquivo descartado (prazo legal).".to_string(),
            }
            .into());
        }
        let file = self
            .storage
            .get(&document.storage_key())
            .await?
            .ok_or(UseCaseError::NotFound("document"))?;
        Ok(GetDocumentFileResponse {
            data: document,
            file,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::usecases::document::attach::{
        AttachRunDocumentRequest, AttachRunDocumentUseCase,
    };
    use crate::application::usecases::document::detach::{
        DetachRunDocumentRequest, DetachRunDocumentUseCase,
    };
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{
        World, folha, forbidden, member, minimal_pdf, rule_code,
    };
    use crate::application::usecases::run::record::RecordRunUseCase;
    use crate::farm_2026_10::REPORTED_NET;

    #[tokio::test]
    async fn the_file_needs_folha_and_detaching_keeps_it_until_retention() {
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
        let (_, document) = AttachRunDocumentUseCase::new(
            world.store.clone(),
            world.store.clone(),
            storage.clone(),
            Arc::new(crate::application::ports::clock::FixedClock(
                "2026-11-06T12:00:00Z".parse().unwrap(),
            )),
        )
        .handle(
            &actor,
            AttachRunDocumentRequest {
                run_id,
                document_date: None,
                bytes: minimal_pdf(),
            },
        )
        .await
        .unwrap()
        .data;
        let get = GetDocumentFileUseCase::new(world.store.clone(), storage.clone());

        let response = get
            .handle(&actor, GetDocumentFileRequest { id: document.id() })
            .await
            .unwrap();
        assert_eq!(response.file.size_bytes, Some(minimal_pdf().len() as u64));
        assert_eq!(
            forbidden(
                get.handle(
                    &member(world.company_id, &["payroll_summary:read", "title:read"]),
                    GetDocumentFileRequest { id: document.id() },
                )
                .await
                .map(|response| response.data)
            ),
            "payroll:read"
        );
        assert!(matches!(
            get.handle(
                &folha(Uuid::now_v7()),
                GetDocumentFileRequest { id: document.id() }
            )
            .await,
            Err(UseCaseError::NotFound("document"))
        ));

        let detach = DetachRunDocumentUseCase::new(world.store.clone());
        detach
            .handle(
                &actor,
                DetachRunDocumentRequest {
                    run_id,
                    document_id: document.id(),
                },
            )
            .await
            .unwrap();
        assert!(matches!(
            detach
                .handle(
                    &actor,
                    DetachRunDocumentRequest {
                        run_id,
                        document_id: document.id(),
                    },
                )
                .await,
            Err(UseCaseError::NotFound("document"))
        ));
        assert!(storage.object(&document.storage_key()).is_some());
        assert!(
            get.handle(&actor, GetDocumentFileRequest { id: document.id() })
                .await
                .is_ok()
        );

        world.store.documents.lock().unwrap()[0] = Document::restore(
            document.id(),
            document.company_id(),
            document.purpose(),
            document.media_type().to_string(),
            document.size_bytes(),
            document.sha256().to_string(),
            document.document_date(),
            document.uploaded_by(),
            document.uploaded_at(),
            Some(shared_kernel::now()),
        );
        assert_eq!(
            rule_code(
                get.handle(&actor, GetDocumentFileRequest { id: document.id() })
                    .await
                    .map(|response| response.data)
            ),
            "document_purged"
        );
    }
}
