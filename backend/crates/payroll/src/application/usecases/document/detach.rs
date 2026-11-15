use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::document_json;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_UPDATE, actor_id, require_write,
};

pub struct DetachRunDocumentRequest {
    pub run_id: Uuid,
    pub document_id: Uuid,
}

pub struct DetachRunDocumentResponse;

pub struct DetachRunDocumentUseCase {
    document_repository: Arc<dyn DocumentRepository>,
}

impl DetachRunDocumentUseCase {
    pub fn new(document_repository: Arc<dyn DocumentRepository>) -> Self {
        Self {
            document_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DetachRunDocumentRequest,
    ) -> Result<DetachRunDocumentResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;

        let (mut link, document) = self
            .document_repository
            .run_documents(actor.company_id(), request.run_id)
            .await?
            .into_iter()
            .find(|(link, _)| link.document_id() == request.document_id)
            .ok_or(UseCaseError::NotFound("document"))?;
        let before = document_json(&link, &document);
        link.detach(actor_id(actor), now())?;
        let action = ActionPerformed::new(
            actor,
            "payroll.run.document_detach",
            "payroll_run",
            link.run_id(),
        )
        .before(before)
        .after(document_json(&link, &document))
        .read_permission(AUDIT_READ_PERMISSION);
        self.document_repository.detach(&link, &action).await?;
        Ok(DetachRunDocumentResponse)
    }
}
