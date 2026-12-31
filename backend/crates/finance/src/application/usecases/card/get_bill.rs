use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::credit_card_repository::BillDetail;
use crate::application::usecases::document::{PAYROLL_LINE, hidden_partners, sees_payroll};
use crate::application::usecases::{Ports, Repositories};

pub struct GetCardBillRequest {
    pub id: Uuid,
}

pub struct GetCardBillResponse {
    pub data: BillDetail,
}

pub struct GetCardBillUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetCardBillUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCardBillRequest,
    ) -> Result<GetCardBillResponse, UseCaseError> {
        actor.require("title:read")?;

        let hidden_partners = hidden_partners(self.ports.partners.as_ref(), actor).await?;
        let mut data = self
            .repositories
            .credit_cards
            .bill(actor.company_id(), request.id, &hidden_partners)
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
