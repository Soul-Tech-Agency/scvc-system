use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, ShiftResponse, ShiftSources, shift_state};

pub struct PurgeShiftRequest {
    pub id: Uuid,
}

pub struct PurgeShiftUseCase {
    sources: ShiftSources,
}

impl PurgeShiftUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeShiftRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require_owner()?;

        let shift = self
            .sources
            .shift_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("shift"))?;
        let action = ActionPerformed::new(actor, "drying.shift.purge", "shift", shift.id())
            .before(shift_state(&shift))
            .personal_fields(PERSONAL_FIELDS);
        self.sources.shift_repository.purge(&shift, &action).await?;

        self.sources.respond(shift).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    #[tokio::test]
    async fn only_the_owner_purges_a_shift_with_its_readings() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let shift = world
            .open_shift(&owner(world.company_id), dryer, "day")
            .await;
        let usecase = PurgeShiftUseCase::new(world.sources());

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["drying_shift:delete"]),
                    PurgeShiftRequest { id: shift.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        usecase
            .handle(
                &owner(world.company_id),
                PurgeShiftRequest { id: shift.id() },
            )
            .await
            .unwrap();
        assert!(world.store.shift(shift.id()).is_none());
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "drying.shift.purge");
        assert_eq!(action.personal_fields, ["/helper_name", "/notes"]);
    }
}
