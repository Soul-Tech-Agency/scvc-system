use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::shown;
use crate::application::repositories::traits::sharing_repository::{PaymentFilter, PaymentView};
use crate::application::usecases::sharing::Sharing;
use crate::application::usecases::{page, refuse_hidden_pay};
use crate::enterprise::entities::intercompany_payment::PaymentSide;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListIntercompanyPaymentsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub side: Option<PaymentSide>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

pub struct ListIntercompanyPaymentsResponse {
    pub data: Vec<PaymentView>,
    pub meta: PageMeta,
}

pub struct ListIntercompanyPaymentsUseCase {
    sharing: Sharing,
}

impl ListIntercompanyPaymentsUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// The payments where the active company is either side, each in that side's view (ADR 0025
    /// Decision 4): B never reads A's transaction or receivable ids, A never B's title, settlement
    /// or partner.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListIntercompanyPaymentsRequest,
    ) -> Result<ListIntercompanyPaymentsResponse, UseCaseError> {
        actor.require("settlement:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = PaymentFilter {
            side: request.side,
            period: DatePeriod::new(request.from, request.to)?,
        };
        let found = self
            .sharing
            .repositories
            .sharing
            .intercompany_views(actor.company_id(), &filter, &page)
            .await?;
        Ok(ListIntercompanyPaymentsResponse {
            meta: PageMeta::new(&page, found.total),
            data: shown(&self.sharing, actor, found.items).await?,
        })
    }
}

pub struct GetIntercompanyPaymentUseCase {
    sharing: Sharing,
}

impl GetIntercompanyPaymentUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    pub async fn handle(&self, actor: &Actor, id: Uuid) -> Result<PaymentView, UseCaseError> {
        actor.require("settlement:read")?;
        refuse_hidden_pay(
            &self.sharing.repositories,
            actor,
            id,
            "intercompany_payment",
        )
        .await?;
        let found = self
            .sharing
            .repositories
            .sharing
            .intercompany_view(actor.company_id(), id)
            .await?;
        shown(&self.sharing, actor, found.into_iter().collect())
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("intercompany_payment"))
    }
}
