use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::shift::{ShiftResponse, ShiftSources, reading_state};

pub struct UpdateReadingRequest {
    pub shift_id: Uuid,
    pub reading_id: Uuid,
    pub read_at: Option<DateTime<Utc>>,
    pub moisture_in: Option<Option<Decimal>>,
    pub moisture_out: Option<Option<Decimal>>,
    pub temperatures: Option<[Option<Decimal>; 3]>,
    pub silo_id: Option<Option<Uuid>>,
}

pub struct UpdateReadingUseCase {
    sources: ShiftSources,
}

impl UpdateReadingUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateReadingRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require("drying_shift:update")?;

        let before = self
            .sources
            .active_shift(actor.company_id(), request.shift_id)
            .await?;
        let current = before
            .find_reading(request.reading_id)
            .ok_or(UseCaseError::NotFound("reading"))?
            .clone();
        let mut values = current.values().clone();
        if let Some(moisture_in) = request.moisture_in {
            values.moisture_in = moisture_in;
        }
        if let Some(moisture_out) = request.moisture_out {
            values.moisture_out = moisture_out;
        }
        if let Some(temperatures) = request.temperatures {
            values.temperatures = temperatures;
        }
        if let Some(silo_id) = request.silo_id {
            values.silo_id = silo_id;
        }
        let read_at = request.read_at.unwrap_or(current.read_at());
        let reading = self
            .sources
            .new_reading(actor, &before, current.id(), read_at, &values, None)
            .await?;
        let mut shift = before.clone();
        shift.put_reading(reading.clone());
        let silo_ids: Vec<Uuid> = reading
            .values()
            .silo_id
            .filter(|silo| Some(*silo) != current.values().silo_id)
            .into_iter()
            .collect();
        let action = ActionPerformed::new(actor, "drying.reading.update", "reading", reading.id())
            .before(reading_state(&before, &current))
            .after(reading_state(&shift, &reading));

        self.sources.save(&before, shift, &silo_ids, action).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, conflict, decimal, integration, invalid, member, owner,
    };
    use crate::application::usecases::reading::add::{AddReadingRequest, AddReadingUseCase};
    use crate::enterprise::entities::shift::ReadingValues;

    fn request(shift_id: Uuid, reading_id: Uuid) -> UpdateReadingRequest {
        UpdateReadingRequest {
            shift_id,
            reading_id,
            read_at: None,
            moisture_in: None,
            moisture_out: None,
            temperatures: None,
            silo_id: None,
        }
    }

    async fn setup(world: &World) -> (Uuid, Uuid, Uuid) {
        let dryer = world.dryer("Secador 1");
        let actor = owner(world.company_id);
        let shift = world.open_shift(&actor, dryer, "day").await;
        let usecase = AddReadingUseCase::new(world.sources());
        let mut ids = Vec::new();
        for time in ["2026-03-15T07:00:00-03:00", "2026-03-15T07:30:00-03:00"] {
            let response = usecase
                .handle(
                    &actor,
                    AddReadingRequest {
                        shift_id: shift.id(),
                        read_at: at(time),
                        values: ReadingValues {
                            moisture_in: Some(decimal("18.5")),
                            ..ReadingValues::default()
                        },
                    },
                )
                .await
                .unwrap();
            ids.push(
                response
                    .data
                    .readings()
                    .iter()
                    .find(|reading| reading.read_at() == at(time))
                    .unwrap()
                    .id(),
            );
        }
        (shift.id(), ids[0], ids[1])
    }

    #[tokio::test]
    async fn fixes_a_value_typed_wrong_and_moves_the_reading_to_a_free_slot_audited() {
        let world = World::new();
        let (shift, first, _) = setup(&world).await;
        let usecase = UpdateReadingUseCase::new(world.sources());
        let actor = integration(world.company_id, &["drying_shift:update"]);

        let response = usecase
            .handle(
                &actor,
                UpdateReadingRequest {
                    read_at: Some(at("2026-03-15T09:00:00-03:00")),
                    moisture_in: Some(Some(decimal("17.5"))),
                    moisture_out: Some(Some(decimal("13"))),
                    ..request(shift, first)
                },
            )
            .await
            .unwrap();

        let times: Vec<_> = response
            .data
            .readings()
            .iter()
            .map(|r| r.read_at())
            .collect();
        assert_eq!(
            times,
            [
                at("2026-03-15T07:30:00-03:00"),
                at("2026-03-15T09:00:00-03:00")
            ]
        );
        let moved = response.data.find_reading(first).unwrap();
        assert_eq!(moved.values().moisture_in, Some(decimal("17.5")));
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "drying.reading.update");
        assert_eq!(action.before.as_ref().unwrap()["moisture_in"], "18.5");
        assert_eq!(action.after.as_ref().unwrap()["moisture_in"], "17.5");
        assert_eq!(
            action.before.as_ref().unwrap()["read_at"],
            serde_json::json!(at("2026-03-15T07:00:00-03:00"))
        );
    }

    #[tokio::test]
    async fn a_taken_slot_a_reading_left_empty_and_other_rules_refuse() {
        let world = World::new();
        let (shift, first, second) = setup(&world).await;
        let usecase = UpdateReadingUseCase::new(world.sources());
        let actor = owner(world.company_id);

        assert_eq!(
            conflict(
                usecase
                    .handle(
                        &actor,
                        UpdateReadingRequest {
                            read_at: Some(at("2026-03-15T07:30:00-03:00")),
                            ..request(shift, first)
                        }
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
                        UpdateReadingRequest {
                            moisture_in: Some(None),
                            ..request(shift, second)
                        }
                    )
                    .await
            )
            .1,
            "Informe ao menos um valor da leitura."
        );
        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &actor,
                        UpdateReadingRequest {
                            moisture_in: Some(Some(decimal("18.55"))),
                            ..request(shift, second)
                        }
                    )
                    .await
            )
            .0,
            "moisture_in"
        );
        assert!(matches!(
            usecase.handle(&actor, request(shift, Uuid::now_v7())).await,
            Err(UseCaseError::NotFound("reading"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["drying_shift:create"]),
                    request(shift, first)
                )
                .await,
            Err(UseCaseError::Forbidden("drying_shift:update"))
        ));
    }

    #[tokio::test]
    async fn the_same_values_write_nothing() {
        let world = World::new();
        let (shift, first, _) = setup(&world).await;
        let writes = world.store.actions().len();

        UpdateReadingUseCase::new(world.sources())
            .handle(
                &owner(world.company_id),
                UpdateReadingRequest {
                    moisture_in: Some(Some(decimal("18.50"))),
                    ..request(shift, first)
                },
            )
            .await
            .unwrap();

        assert_eq!(world.store.actions().len(), writes);
    }
}
