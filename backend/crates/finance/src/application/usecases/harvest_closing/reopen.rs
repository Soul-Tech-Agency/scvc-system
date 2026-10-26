use std::collections::HashMap;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ClosingView, Known, closing_json, subject_ids, view};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Ports, Repositories};

pub struct ReopenHarvestClosingRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct ReopenHarvestClosingResponse {
    pub data: ClosingView,
}

pub struct ReopenHarvestClosingUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ReopenHarvestClosingUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenHarvestClosingRequest,
    ) -> Result<ReopenHarvestClosingResponse, UseCaseError> {
        actor.require_owner()?;
        let stored = self
            .repositories
            .harvest_closings
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest_closing"))?;
        let mut closing = stored.clone();
        closing.reopen(actor.caller().require_user()?, &request.reason, Utc::now())?;
        let mut changes = Changes::audited(
            ActionPerformed::new(
                actor,
                "finance.harvest_closing.reopen",
                "harvest_closing",
                closing.id(),
            )
            .before(closing_json(&stored))
            .after(closing_json(&closing))
            .personal_fields(["/reopen_reason"])
            .subject_ids(subject_ids(&closing)),
        );
        changes
            .harvest_closings
            .push(Stored::Changed(closing.clone()));
        self.repositories.unit_of_work.commit(changes).await?;
        let data = view(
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
        Ok(ReopenHarvestClosingResponse { data })
    }
}
