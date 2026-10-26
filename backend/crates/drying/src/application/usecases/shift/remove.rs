use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, ShiftResponse, ShiftSources, shift_state};

pub struct RemoveShiftRequest {
    pub id: Uuid,
}

pub struct RemoveShiftUseCase {
    sources: ShiftSources,
}

impl RemoveShiftUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveShiftRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require("drying_shift:delete")?;

        let before = self
            .sources
            .active_shift(actor.company_id(), request.id)
            .await?;
        let mut shift = before.clone();
        shift.remove(Utc::now());

        let action = ActionPerformed::new(actor, "drying.shift.remove", "shift", shift.id())
            .before(shift_state(&before))
            .after(shift_state(&shift))
            .personal_fields(PERSONAL_FIELDS);
        self.sources.save(&before, shift, &[], action).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    #[tokio::test]
    async fn removes_the_shift_and_frees_its_dryer_date_and_period() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let shift = world
            .open_shift(&owner(world.company_id), dryer, "day")
            .await;
        let usecase = RemoveShiftUseCase::new(world.sources());

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["drying_shift:update"]),
                    RemoveShiftRequest { id: shift.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("drying_shift:delete"))
        ));
        let response = usecase
            .handle(
                &member(world.company_id, &["drying_shift:delete"]),
                RemoveShiftRequest { id: shift.id() },
            )
            .await
            .unwrap();
        assert!(response.data.is_removed());
        assert_eq!(
            world.store.actions().pop().unwrap().action,
            "drying.shift.remove"
        );
        assert!(matches!(
            usecase
                .handle(
                    &owner(world.company_id),
                    RemoveShiftRequest { id: shift.id() }
                )
                .await,
            Err(UseCaseError::NotFound("shift"))
        ));
        world
            .open_shift(&owner(world.company_id), dryer, "day")
            .await;
    }
}
