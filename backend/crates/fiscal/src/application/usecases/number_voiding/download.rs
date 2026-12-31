use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::invoice_repository::InvoiceRepository;

pub struct DownloadVoidingRequest {
    pub id: Uuid,
}

pub struct DownloadVoidingResponse {
    pub data: Vec<u8>,
    pub file_name: String,
}

pub struct DownloadVoidingUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
}

impl DownloadVoidingUseCase {
    pub fn new(invoice_repository: Arc<dyn InvoiceRepository>) -> Self {
        Self { invoice_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DownloadVoidingRequest,
    ) -> Result<DownloadVoidingResponse, UseCaseError> {
        actor.require("invoice:read")?;
        let company_id = actor.company_id();
        let range = self
            .invoice_repository
            .find_voiding(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("number_voiding"))?
            .range;
        let data = self
            .invoice_repository
            .voiding_xml(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("file"))?;
        Ok(DownloadVoidingResponse {
            data,
            file_name: format!("inutilizacao-{}.xml", range.name()),
        })
    }
}
