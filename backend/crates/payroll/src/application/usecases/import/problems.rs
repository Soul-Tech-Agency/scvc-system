use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::application::usecases::{PAYROLL_CREATE, require_write};
use crate::enterprise::entities::import::Import;

pub struct GetImportProblemsRequest {
    pub id: Uuid,
}

pub struct GetImportProblemsResponse {
    pub data: Import,
}

pub struct GetImportProblemsUseCase {
    import_repository: Arc<dyn ImportRepository>,
}

impl GetImportProblemsUseCase {
    pub fn new(import_repository: Arc<dyn ImportRepository>) -> Self {
        Self { import_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetImportProblemsRequest,
    ) -> Result<GetImportProblemsResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;
        let import = self
            .import_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("import"))?;
        Ok(GetImportProblemsResponse { data: import })
    }
}
