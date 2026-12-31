use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ClosingView, Known, prepare, view};
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::value_objects::calendar::{end_of, start_of};

pub struct PreviewHarvestClosingRequest {
    pub harvest_id: Option<Uuid>,
}

pub struct PreviewHarvestClosingResponse {
    pub data: ClosingView,
    /// The refused tickets left out because the old ticket each may redo wasn't reviewed.
    pub tickets_in_review: usize,
    /// The tickets of the harvest typed by hand that nobody approved yet: the closing goes without
    /// them, and they don't hold it.
    pub tickets_awaiting_approval: i64,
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
        let now = Utc::now();
        let prepared = prepare(
            &self.repositories,
            &self.ports,
            actor,
            harvest_id,
            None,
            now,
        )
        .await?;
        let tickets_awaiting_approval = self
            .ports
            .tickets
            .manual_tickets_awaiting_approval(
                actor.company_id(),
                &prepared.product_ids,
                harvest_id,
                start_of(prepared.harvest.starts_on),
                now.min(end_of(prepared.harvest.ends_on)),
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
            tickets_awaiting_approval,
        })
    }
}
