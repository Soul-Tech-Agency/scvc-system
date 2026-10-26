use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::shift::{ShiftResponse, ShiftSources, reading_state};
use crate::enterprise::entities::shift::ReadingValues;

pub struct AddReadingRequest {
    pub shift_id: Uuid,
    pub read_at: DateTime<Utc>,
    pub values: ReadingValues,
}

pub struct AddReadingUseCase {
    sources: ShiftSources,
}

impl AddReadingUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AddReadingRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require("drying_shift:create")?;
        actor.caller().require_user()?;

        let before = self
            .sources
            .active_shift(actor.company_id(), request.shift_id)
            .await?;
        let reading = self
            .sources
            .new_reading(
                actor,
                &before,
                Uuid::now_v7(),
                request.read_at,
                &request.values,
                None,
            )
            .await?;
        let silo_ids: Vec<Uuid> = reading.values().silo_id.into_iter().collect();
        let action = ActionPerformed::new(actor, "drying.reading.add", "reading", reading.id())
            .after(reading_state(&before, &reading));
        let mut shift = before.clone();
        shift.put_reading(reading);

        self.sources.save(&before, shift, &silo_ids, action).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, conflict, decimal, integration, invalid, member, owner,
    };
    use crate::enterprise::entities::silo::Silo;

    fn values(silo_id: Option<Uuid>) -> ReadingValues {
        ReadingValues {
            moisture_in: Some(decimal("18.5")),
            moisture_out: Some(decimal("13.5")),
            temperatures: [
                Some(decimal("85.0")),
                Some(decimal("42.0")),
                Some(decimal("38.0")),
            ],
            silo_id,
        }
    }

    fn request(shift_id: Uuid, time: &str, silo_id: Option<Uuid>) -> AddReadingRequest {
        AddReadingRequest {
            shift_id,
            read_at: at(time),
            values: values(silo_id),
        }
    }

    #[tokio::test]
    async fn carlos_records_the_seven_thirty_reading_on_its_slot_with_the_silo() {
        let world = World::new();
        world.now("2026-03-15T07:31:00-03:00");
        let dryer = world.dryer("Secador 1");
        let silo = world.silo("Silo 3");
        let carlos = world.operator("Carlos", &["drying_shift:create"]);
        let shift = world.open_shift(&carlos, dryer, "day").await;

        let response = AddReadingUseCase::new(world.sources())
            .handle(
                &carlos,
                request(shift.id(), "2026-03-15T07:30:00-03:00", Some(silo)),
            )
            .await
            .unwrap();

        let reading = &response.data.readings()[0];
        assert_eq!(reading.read_at(), at("2026-03-15T07:30:00-03:00"));
        assert_eq!(reading.values().moisture_in, Some(decimal("18.5")));
        assert_eq!(reading.values().temperatures[0].unwrap().to_string(), "85");
        assert_eq!(response.labels.silo_name(silo), Some("Silo 3"));
        assert_eq!(response.data.points_removed(), Some(decimal("5")));
        assert_eq!(response.data.version(), 2);
        assert_eq!(world.store.shift(shift.id()).unwrap().readings().len(), 1);
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "drying.reading.add");
        assert_eq!(action.entity_id, reading.id());
        assert_eq!(
            action.after.as_ref().unwrap()["shift_id"],
            serde_json::json!(shift.id())
        );
        assert_eq!(action.after.as_ref().unwrap()["moisture_in"], "18.5");
    }

    #[tokio::test]
    async fn the_grid_and_now_limit_the_slot_and_one_reading_per_slot() {
        let world = World::new();
        world.now("2026-03-15T07:48:00-03:00");
        let dryer = world.dryer("Secador 1");
        let actor = owner(world.company_id);
        let shift = world.open_shift(&actor, dryer, "day").await;
        let usecase = AddReadingUseCase::new(world.sources());

        usecase
            .handle(
                &actor,
                request(shift.id(), "2026-03-15T08:00:00-03:00", None),
            )
            .await
            .unwrap();
        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &actor,
                        request(shift.id(), "2026-03-15T08:30:00-03:00", None)
                    )
                    .await
            ),
            (
                "read_at",
                "O horário ainda não chegou: registre até as 08:00.".to_string()
            )
        );
        assert_eq!(
            conflict(
                usecase
                    .handle(
                        &actor,
                        request(shift.id(), "2026-03-15T08:00:00-03:00", None)
                    )
                    .await
            ),
            "reading_exists"
        );
        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &actor,
                        request(shift.id(), "2026-03-15T06:30:00-03:00", None)
                    )
                    .await
            )
            .1,
            "O horário está fora do turno: 07:00 às 19:00."
        );
    }

    #[tokio::test]
    async fn the_silo_comes_from_the_company_and_not_removed() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let actor = owner(world.company_id);
        let shift = world.open_shift(&actor, dryer, "day").await;
        let mut removed = Silo::new(world.company_id, "Silo 0").unwrap();
        removed.remove(chrono::Utc::now());
        let removed_id = removed.id();
        world.store.add_silo(removed);
        let theirs = Silo::new(Uuid::now_v7(), "Silo 9").unwrap();
        let theirs_id = theirs.id();
        world.store.add_silo(theirs);
        let usecase = AddReadingUseCase::new(world.sources());

        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &actor,
                        request(shift.id(), "2026-03-15T07:00:00-03:00", Some(removed_id))
                    )
                    .await
            ),
            ("silo_id", "Este silo foi removido.".to_string())
        );
        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    request(shift.id(), "2026-03-15T07:00:00-03:00", Some(theirs_id))
                )
                .await,
            Err(UseCaseError::NotFound("silo"))
        ));
    }

    #[tokio::test]
    async fn needs_drying_shift_create_a_person_and_a_shift_of_the_company() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let shift = world
            .open_shift(&owner(world.company_id), dryer, "day")
            .await;
        let usecase = AddReadingUseCase::new(world.sources());
        let slot = "2026-03-15T07:00:00-03:00";

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["drying_shift:update"]),
                    request(shift.id(), slot, None)
                )
                .await,
            Err(UseCaseError::Forbidden("drying_shift:create"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &integration(world.company_id, &["drying_shift:create"]),
                    request(shift.id(), slot, None)
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            usecase
                .handle(&owner(Uuid::now_v7()), request(shift.id(), slot, None))
                .await,
            Err(UseCaseError::NotFound("shift"))
        ));
    }
}
