use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::credit_card_repository::BillDetail;
use crate::application::usecases::Repositories;
use crate::application::usecases::document::sees_payroll;

pub struct GetCardBillRequest {
    pub id: Uuid,
}

pub struct GetCardBillResponse {
    pub data: BillDetail,
}

pub struct GetCardBillUseCase {
    repositories: Repositories,
}

impl GetCardBillUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCardBillRequest,
    ) -> Result<GetCardBillResponse, UseCaseError> {
        actor.require("title:read")?;

        let mut data = self
            .repositories
            .credit_cards
            .bill(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card_bill"))?;

        if sees_payroll(actor) {
            for payment in &mut data.payments {
                payment.documents_restricted = false;
            }
        }
        Ok(GetCardBillResponse { data })
    }
}
