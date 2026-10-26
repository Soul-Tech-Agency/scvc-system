use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::closing_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, require_system};
use crate::enterprise::entities::harvest_closing::SurplusAnswer;

pub enum SurplusResult {
    Recorded(Vec<(Uuid, Uuid)>),
    Rejected(String),
}

pub struct ApplyHarvestSurplusResultRequest {
    pub closing_id: Uuid,
    pub result: SurplusResult,
    pub inbox: InboxEntry,
}

pub struct ApplyHarvestSurplusResultResponse {
    pub applied: bool,
}

pub struct ApplyHarvestSurplusResultUseCase {
    repositories: Repositories,
}

impl ApplyHarvestSurplusResultUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ApplyHarvestSurplusResultRequest,
    ) -> Result<ApplyHarvestSurplusResultResponse, UseCaseError> {
        require_system(actor)?;
        let stored = self
            .repositories
            .harvest_closings
            .find(actor.company_id(), request.closing_id)
            .await?;
        let mut changes = Changes::received(request.inbox);
        let mut applied = false;
        if let Some(stored) = stored {
            let mut closing = stored.clone();
            let answer = match &request.result {
                SurplusResult::Recorded(movements) => SurplusAnswer::Recorded(movements),
                SurplusResult::Rejected(code) => SurplusAnswer::Rejected(code),
            };
            if closing.apply_surplus(answer) {
                applied = true;
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.harvest_closing.apply_surplus_result",
                        "harvest_closing",
                        closing.id(),
                    )
                    .before(closing_json(&stored))
                    .after(closing_json(&closing))
                    .personal_fields(["/reopen_reason"]),
                );
                changes.harvest_closings.push(Stored::Changed(closing));
            }
        }
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(ApplyHarvestSurplusResultResponse { applied })
    }
}
