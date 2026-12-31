use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ClosingView, Known, prepare, view};
use crate::application::usecases::{Ports, Repositories, invalid};

pub struct PreviewHarvestClosingRequest {
    pub harvest_id: Option<Uuid>,
}

pub struct PreviewHarvestClosingResponse {
    pub data: ClosingView,
    /// The refused tickets left out because the old ticket each may redo wasn't reviewed.
    pub tickets_in_review: usize,
}

pub struct PreviewHarvestClosingUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl PreviewHarvestClosingUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewHarvestClosingRequest,
    ) -> Result<PreviewHarvestClosingResponse, UseCaseError> {
        actor.require("harvest_closing:create")?;
        let harvest_id = request
            .harvest_id
            .ok_or_else(|| invalid("harvest_id", "Informe a safra."))?;
        let prepared = prepare(
            &self.repositories,
            &self.ports,
            actor,
            harvest_id,
            None,
            Utc::now(),
        )
        .await?;
        let tickets_in_review = prepared.tickets_in_review;
        let data = view(
            &self.ports,
            actor,
            prepared.closing,
            Known {
                harvest: Some(prepared.harvest),
                board_prices: prepared.board_prices,
                scale_codes: Some(prepared.scale_codes),
            },
        )
        .await?;
        Ok(PreviewHarvestClosingResponse {
            data,
            tickets_in_review,
        })
    }
}
