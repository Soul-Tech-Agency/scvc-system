use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::shift::{ShiftResponse, ShiftSources, reading_state};

pub struct RemoveReadingRequest {
    pub shift_id: Uuid,
    pub reading_id: Uuid,
}

pub struct RemoveReadingUseCase {
    sources: ShiftSources,
}

impl RemoveReadingUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveReadingRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require("drying_shift:update")?;

        let before = self
            .sources
            .active_shift(actor.company_id(), request.shift_id)
            .await?;
        let mut shift = before.clone();
        let reading = shift
            .take_reading(request.reading_id)
            .ok_or(UseCaseError::NotFound("reading"))?;
        let action = ActionPerformed::new(actor, "drying.reading.remove", "reading", reading.id())
            .before(reading_state(&before, &reading));

        self.sources.save(&before, shift, &[], action).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, at, decimal, member, owner};
    use crate::application::usecases::reading::add::{AddReadingRequest, AddReadingUseCase};
    use crate::enterprise::entities::shift::ReadingValues;

    #[tokio::test]
    async fn removes_a_reading_leaving_its_slot_empty_audited() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let actor = owner(world.company_id);
        let shift = world.open_shift(&actor, dryer, "day").await;
        let added = AddReadingUseCase::new(world.sources())
            .handle(
                &actor,
                AddReadingRequest {
                    shift_id: shift.id(),
                    read_at: at("2026-03-15T07:30:00-03:00"),
                    values: ReadingValues {
                        moisture_out: Some(decimal("13")),
                        ..ReadingValues::default()
                    },
                },
            )
            .await
            .unwrap();
        let reading = added.data.readings()[0].id();
        let usecase = RemoveReadingUseCase::new(world.sources());

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["drying_shift:delete"]),
                    RemoveReadingRequest {
                        shift_id: shift.id(),
                        reading_id: reading
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("drying_shift:update"))
        ));
        let response = usecase
            .handle(
                &member(world.company_id, &["drying_shift:update"]),
                RemoveReadingRequest {
                    shift_id: shift.id(),
                    reading_id: reading,
                },
            )
            .await
            .unwrap();

        assert!(response.data.readings().is_empty());
        assert_eq!(response.data.avg_moisture_out(), None);
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "drying.reading.remove");
        assert_eq!(action.before.as_ref().unwrap()["moisture_out"], "13");
        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    RemoveReadingRequest {
                        shift_id: shift.id(),
                        reading_id: reading
                    }
                )
                .await,
            Err(UseCaseError::NotFound("reading"))
        ));
    }
}
