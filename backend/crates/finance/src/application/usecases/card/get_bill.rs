use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::credit_card_repository::BillDetail;
use crate::application::usecases::Repositories;
use crate::application::usecases::document::sees_payroll;

/// What who has no Folha reads instead of a payroll title's description.
const PAYROLL_LINE: &str = "Pagamento de pessoal";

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
        } else {
            for line in data.lines.iter_mut().filter(|line| line.payroll) {
                line.description = Some(PAYROLL_LINE.to_string());
            }
        }
        Ok(GetCardBillResponse { data })
    }
}
