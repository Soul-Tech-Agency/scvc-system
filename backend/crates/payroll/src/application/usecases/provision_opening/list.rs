use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::enterprise::entities::provision_opening::ProvisionOpening;

pub struct ListProvisionOpeningsRequest {
    pub employee_id: Option<Uuid>,
}

pub struct ListProvisionOpeningsResponse {
    pub data: Vec<ProvisionOpening>,
}

pub struct ListProvisionOpeningsUseCase {
    provision_opening_repository: Arc<dyn ProvisionOpeningRepository>,
}

impl ListProvisionOpeningsUseCase {
    pub fn new(provision_opening_repository: Arc<dyn ProvisionOpeningRepository>) -> Self {
        Self {
            provision_opening_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListProvisionOpeningsRequest,
    ) -> Result<ListProvisionOpeningsResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;

        let data = self
            .provision_opening_repository
            .list(actor.company_id(), request.employee_id)
            .await?;
        Ok(ListProvisionOpeningsResponse { data })
    }
}
