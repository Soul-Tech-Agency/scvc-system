use std::sync::Arc;

use shared_kernel::{Actor, Page, PageRequest, UseCaseError};

use super::{ImportDeps, creator};
use crate::enterprise::entities::invoice_import::ImportBatch;
use crate::enterprise::value_objects::import::ImportStatus;

pub struct ListImportsRequest {
    pub status: Option<String>,
    pub page: PageRequest,
}

pub struct ListImportsUseCase {
    deps: Arc<ImportDeps>,
}

impl ListImportsUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListImportsRequest,
    ) -> Result<Page<ImportBatch>, UseCaseError> {
        let creator = creator(actor)?;
        let status = request
            .status
            .as_deref()
            .filter(|status| !status.is_empty())
            .map(str::parse::<ImportStatus>)
            .transpose()?;
        Ok(self
            .deps
            .imports
            .list(actor.company_id(), &creator, status, &request.page)
            .await?)
    }
}
