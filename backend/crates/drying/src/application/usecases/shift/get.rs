use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ShiftResponse, ShiftSources};

pub struct GetShiftRequest {
    pub id: Uuid,
}

pub struct GetShiftUseCase {
    sources: ShiftSources,
}

impl GetShiftUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetShiftRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require("drying_shift:read")?;

        let shift = self
            .sources
            .active_shift(actor.company_id(), request.id)
            .await?;
        self.sources.respond(shift).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    #[tokio::test]
    async fn gets_a_shift_of_the_company_not_removed() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let shift = world
            .open_shift(&owner(world.company_id), dryer, "night")
            .await;
        let usecase = GetShiftUseCase::new(world.sources());

        let response = usecase
            .handle(
                &member(world.company_id, &["drying_shift:read"]),
                GetShiftRequest { id: shift.id() },
            )
            .await
            .unwrap();
        assert_eq!(response.data, shift);
        assert!(matches!(
            usecase
                .handle(&owner(Uuid::now_v7()), GetShiftRequest { id: shift.id() })
                .await,
            Err(UseCaseError::NotFound("shift"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &[]),
                    GetShiftRequest { id: shift.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("drying_shift:read"))
        ));
    }
}
