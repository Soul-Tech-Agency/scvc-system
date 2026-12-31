use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ClosingView, Known, mark_outdated, view};
use crate::application::usecases::{Ports, Repositories};

pub struct GetHarvestClosingRequest {
    pub id: Uuid,
}

pub struct GetHarvestClosingResponse {
    pub data: ClosingView,
}

pub struct GetHarvestClosingUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetHarvestClosingUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetHarvestClosingRequest,
    ) -> Result<GetHarvestClosingResponse, UseCaseError> {
        actor.require("finance_report:read")?;
        let closing = self
            .repositories
            .harvest_closings
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest_closing"))?;
        let mut data = view(
            &self.ports,
            actor,
            closing,
            Known {
                harvest: None,
                board_prices: HashMap::new(),
                scale_codes: None,
            },
        )
        .await?;
        mark_outdated(
            &self.ports,
            actor.company_id(),
            std::slice::from_mut(&mut data),
        )
        .await?;
        Ok(GetHarvestClosingResponse { data })
    }
}
