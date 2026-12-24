use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NewReport, attachable_run, check_report, new_report, report_date};
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::single_chunk;
use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run_document::RunDocument;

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
        let run = attachable_run(&*self.run_repository, actor, request.run_id).await?;
        let media = check_report(&request.bytes)?;
        let document_date = report_date(&run, request.document_date, self.clock.today())?;
        let NewReport {
            document,
            link,
            action,
        } = new_report(
            actor,
            &run,
            media,
            &request.bytes,
            document_date,
            self.clock.now(),
        )?;

        let key = document.storage_key();
        self.storage.put(&key, single_chunk(request.bytes)).await?;
        if let Err(error) = self
            .document_repository
            .attach(&document, &link, &action)
            .await
        {
            if let Err(cleanup) = self.storage.delete(&key).await {
                tracing::warn!(error = %cleanup, "payroll document left in storage after a failed attach");
            }
            return Err(error.into());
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
    use crate::application::usecases::fixtures::october::{record_request, seed};
    use crate::application::usecases::fixtures::{
        World, folha, forbidden, invalid_field, member, minimal_pdf,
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
}
