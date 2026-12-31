use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::issuing::{IssuingDeps, active_documents};
use crate::application::ports::partner_directory::PartnerDocument;

pub struct ListRecipientsRequest {
    pub sale_id: Uuid,
}

pub struct ListRecipientsResponse {
    pub data: Vec<PartnerDocument>,
}

/// The documents of the sale's buyer that its note can go to (#139).
pub struct ListRecipientsUseCase {
    deps: Arc<IssuingDeps>,
}

impl ListRecipientsUseCase {
    pub fn new(deps: Arc<IssuingDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRecipientsRequest,
    ) -> Result<ListRecipientsResponse, UseCaseError> {
        actor.require("invoice:create")?;
        let company_id = actor.company_id();
        let sale = self
            .deps
            .finance
            .sales(company_id, &[request.sale_id])
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("sale"))?;
        let Some(buyer_id) = sale.buyer_id else {
            return Ok(ListRecipientsResponse { data: Vec::new() });
        };
        let documents = self
            .deps
            .partners
            .documents(company_id, &[buyer_id])
            .await?;
        Ok(ListRecipientsResponse {
            data: active_documents(&documents, buyer_id)
                .into_iter()
                .cloned()
                .collect(),
        })
    }
}
