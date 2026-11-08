use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::view::{enrich, full_json};
use super::{ImportDeps, company_documents, own_batch};
use crate::enterprise::value_objects::import::PAGE_SIZE;

pub struct GetImportRequest {
    pub id: Uuid,
    pub page: u32,
}

pub struct GetImportResponse {
    pub data: Value,
}

pub struct GetImportUseCase {
    deps: Arc<ImportDeps>,
}

impl GetImportUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetImportRequest,
    ) -> Result<GetImportResponse, UseCaseError> {
        let batch = own_batch(&self.deps, actor, request.id).await?;
        let rows = self.deps.imports.rows(actor.company_id(), batch.id).await?;
        let listed: Vec<_> = rows.iter().filter(|row| row.is_listed()).cloned().collect();
        let start = (request.page.max(1) as usize - 1) * PAGE_SIZE;
        let page_rows: Vec<_> = listed.iter().skip(start).take(PAGE_SIZE).cloned().collect();
        let documents = company_documents(&self.deps, actor.company_id()).await?;
        let enrichment = enrich(&self.deps, actor, &page_rows, &documents).await?;
        Ok(GetImportResponse {
            data: full_json(&batch, &rows, &page_rows, &enrichment, &documents),
        })
    }
}
