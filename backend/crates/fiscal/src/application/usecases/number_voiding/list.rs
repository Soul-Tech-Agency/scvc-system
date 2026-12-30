use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::member_directory::MemberDirectory;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::unique;
use crate::enterprise::entities::number_voiding::NumberVoiding;

pub struct ListVoidingsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListVoidingsResponse {
    pub data: Vec<NumberVoiding>,
    pub meta: PageMeta,
    pub senders: HashMap<Uuid, String>,
}

pub struct ListVoidingsUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl ListVoidingsUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            invoice_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListVoidingsRequest,
    ) -> Result<ListVoidingsResponse, UseCaseError> {
        actor.require("invoice:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let voidings = self
            .invoice_repository
            .voidings(actor.company_id(), &page)
            .await?;
        let ids = unique(
            voidings
                .items
                .iter()
                .filter_map(|voiding| voiding.sent_by)
                .collect(),
        );
        let senders = if ids.is_empty() {
            HashMap::new()
        } else {
            self.members.names(actor.company_id(), &ids).await?
        };
        Ok(ListVoidingsResponse {
            meta: PageMeta::new(&page, voidings.total),
            data: voidings.items,
            senders,
        })
    }
}
