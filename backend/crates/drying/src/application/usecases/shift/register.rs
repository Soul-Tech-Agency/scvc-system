use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, ShiftResponse, ShiftSources, shift_state};
use crate::enterprise::entities::shift::{OpenShift, ReadingValues, Shift};
use crate::enterprise::value_objects::shift_period::ShiftPeriod;

pub struct ReadingInput {
    pub read_at: DateTime<Utc>,
    pub values: ReadingValues,
}

pub struct RegisterShiftRequest {
    pub dryer_id: Uuid,
    pub date: NaiveDate,
    pub period: String,
    pub operator_user_id: Option<Uuid>,
    pub helper_name: Option<String>,
    pub product_id: Option<Uuid>,
    pub notes: Option<String>,
    pub readings: Vec<ReadingInput>,
}

pub struct RegisterShiftUseCase {
    sources: ShiftSources,
}

impl RegisterShiftUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterShiftRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require("drying_shift:create")?;
        let user_id = actor.caller().require_user()?;
        let company_id = actor.company_id();

        let operator_user_id = request.operator_user_id.unwrap_or(user_id);
        let mut shift = Shift::open(
            company_id,
            OpenShift {
                dryer_id: request.dryer_id,
                date: request.date,
                period: ShiftPeriod::parse(&request.period)?,
                operator_user_id,
                helper_name: request.helper_name.as_deref(),
                product_id: request.product_id,
                notes: request.notes.as_deref(),
            },
            self.sources.today(),
        )?;
        let dryer = self
            .sources
            .dryer_repository
            .find(company_id, shift.dryer_id())
            .await?
            .ok_or(UseCaseError::NotFound("dryer"))?;
        if dryer.is_removed() {
            return Err(DomainError::Invalid {
                field: "dryer_id",
                message: "Este secador foi removido.".to_string(),
            }
            .into());
        }
        self.sources.check_operator(actor, operator_user_id).await?;
        if let Some(product_id) = shift.product_id() {
            self.sources.check_product(company_id, product_id).await?;
        }
        if self
            .sources
            .shift_repository
            .exists(company_id, shift.dryer_id(), shift.date(), shift.period())
            .await?
        {
            return Err(shift_exists());
        }
        let mut silo_ids = Vec::new();
        for (index, input) in request.readings.iter().enumerate() {
            let reading = self
                .sources
                .new_reading(
                    actor,
                    &shift,
                    Uuid::now_v7(),
                    input.read_at,
                    &input.values,
                    Some(index),
                )
                .await?;
            silo_ids.extend(reading.values().silo_id);
            shift.put_reading(reading);
        }

        let action = ActionPerformed::new(actor, "drying.shift.register", "shift", shift.id())
            .after(shift_state(&shift))
            .personal_fields(PERSONAL_FIELDS);
        self.sources
            .shift_repository
            .register(&shift, &silo_ids, &action)
            .await?;

        self.sources.respond(shift).await
    }
}

pub fn shift_exists() -> UseCaseError {
    UseCaseError::Conflict {
        code: "shift_exists",
        message: "Este turno já foi aberto.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, conflict, date, decimal, integration, invalid, member, owner,
    };
    use crate::enterprise::entities::dryer::Dryer;

    fn request(dryer_id: Uuid, period: &str) -> RegisterShiftRequest {
        RegisterShiftRequest {
            dryer_id,
            date: date("2026-03-15"),
            period: period.to_string(),
            operator_user_id: None,
            helper_name: None,
            product_id: None,
            notes: None,
            readings: Vec::new(),
        }
    }

    fn reading(time: &str, moisture_in: &str) -> ReadingInput {
        ReadingInput {
            read_at: at(time),
            values: ReadingValues {
                moisture_in: Some(decimal(moisture_in)),
                ..ReadingValues::default()
            },
        }
    }

    #[tokio::test]
    async fn the_operator_who_opens_the_day_shift_runs_it_with_the_helper_typed() {
        let world = World::new();
        world.now("2026-03-15T07:10:00-03:00");
        let dryer = world.dryer("Secador 1");
        let carlos = world.operator("Carlos", &["drying_shift:create"]);

        let response = RegisterShiftUseCase::new(world.sources())
            .handle(
                &carlos,
                RegisterShiftRequest {
                    helper_name: Some(" João ".to_string()),
                    notes: Some("Secando soja úmida".to_string()),
                    ..request(dryer, "day")
                },
            )
            .await
            .unwrap();

        let shift = &response.data;
        assert_eq!(shift.starts_at(), at("2026-03-15T07:00:00-03:00"));
        assert_eq!(shift.ends_at(), at("2026-03-15T19:00:00-03:00"));
        assert_eq!(shift.operator_user_id(), carlos.user_id().unwrap());
        assert_eq!(
            response.labels.operator_name(shift.operator_user_id()),
            Some("Carlos")
        );
        assert_eq!(
            response.labels.dryer(dryer).unwrap().temperature_names()[0],
            "Temperatura 1"
        );
        assert_eq!(shift.helper_name(), Some("João"));
        assert_eq!(world.store.shift(shift.id()).unwrap(), *shift);
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "drying.shift.register");
        assert_eq!(actions[0].after.as_ref().unwrap()["helper_name"], "João");
        assert_eq!(actions[0].personal_fields, ["/helper_name", "/notes"]);
    }

    #[tokio::test]
    async fn opens_with_its_first_readings_in_time_order_naming_a_bad_one_by_index() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let actor = owner(world.company_id);

        let (field, message) = invalid(
            RegisterShiftUseCase::new(world.sources())
                .handle(
                    &actor,
                    RegisterShiftRequest {
                        readings: vec![
                            reading("2026-03-15T07:00:00-03:00", "18"),
                            reading("2026-03-15T07:40:00-03:00", "18"),
                        ],
                        ..request(dryer, "day")
                    },
                )
                .await,
        );
        assert_eq!(field, "readings.1.read_at");
        assert_eq!(
            message,
            "Escolha um horário da grade: na hora cheia ou na meia hora."
        );
        assert_eq!(
            conflict(
                RegisterShiftUseCase::new(world.sources())
                    .handle(
                        &actor,
                        RegisterShiftRequest {
                            readings: vec![
                                reading("2026-03-15T07:00:00-03:00", "18"),
                                reading("2026-03-15T07:00:00-03:00", "17"),
                            ],
                            ..request(dryer, "day")
                        },
                    )
                    .await
            ),
            "reading_exists"
        );

        let response = RegisterShiftUseCase::new(world.sources())
            .handle(
                &actor,
                RegisterShiftRequest {
                    readings: vec![
                        reading("2026-03-15T08:00:00-03:00", "18"),
                        reading("2026-03-15T07:30:00-03:00", "19"),
                    ],
                    ..request(dryer, "day")
                },
            )
            .await
            .unwrap();
        assert_eq!(
            response.data.readings()[0].read_at(),
            at("2026-03-15T07:30:00-03:00")
        );
        assert_eq!(response.data.avg_moisture_in(), Some(decimal("18.5")));
    }

    #[tokio::test]
    async fn the_same_dryer_date_and_period_opens_once() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let actor = owner(world.company_id);
        let usecase = RegisterShiftUseCase::new(world.sources());
        usecase.handle(&actor, request(dryer, "day")).await.unwrap();

        assert_eq!(
            conflict(usecase.handle(&actor, request(dryer, "day")).await),
            "shift_exists"
        );
        assert!(
            usecase
                .handle(&actor, request(dryer, "night"))
                .await
                .is_ok()
        );
        let other = world.dryer("Secador 2");
        assert!(usecase.handle(&actor, request(other, "day")).await.is_ok());
    }

    #[tokio::test]
    async fn refuses_a_future_date_a_removed_dryer_an_unknown_one_and_a_bad_period() {
        let world = World::new();
        world.now("2026-03-15T23:00:00-03:00");
        let dryer = world.dryer("Secador 1");
        let mut removed = Dryer::new(world.company_id, "Secador 0", None).unwrap();
        removed.remove(chrono::Utc::now());
        let removed_id = removed.id();
        world.store.add_dryer(removed);
        let actor = owner(world.company_id);
        let usecase = RegisterShiftUseCase::new(world.sources());

        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &actor,
                        RegisterShiftRequest {
                            date: date("2026-03-16"),
                            ..request(dryer, "day")
                        }
                    )
                    .await
            ),
            ("date", "A data não pode ser no futuro.".to_string())
        );
        assert_eq!(
            invalid(usecase.handle(&actor, request(removed_id, "day")).await),
            ("dryer_id", "Este secador foi removido.".to_string())
        );
        assert!(matches!(
            usecase.handle(&actor, request(Uuid::now_v7(), "day")).await,
            Err(UseCaseError::NotFound("dryer"))
        ));
        assert_eq!(
            invalid(usecase.handle(&actor, request(dryer, "dia")).await).0,
            "period"
        );
        assert!(
            usecase
                .handle(&owner(Uuid::now_v7()), request(dryer, "day"))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn the_operator_is_a_member_and_the_product_a_grain_of_the_company() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let actor = owner(world.company_id);
        let usecase = RegisterShiftUseCase::new(world.sources());
        let carlos = Uuid::now_v7();
        world.add_member(carlos, "Carlos");

        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    RegisterShiftRequest {
                        operator_user_id: Some(Uuid::now_v7()),
                        ..request(dryer, "day")
                    }
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &actor,
                        RegisterShiftRequest {
                            product_id: Some(world.diesel),
                            ..request(dryer, "day")
                        }
                    )
                    .await
            ),
            ("product_id", "Escolha um grão.".to_string())
        );
        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    RegisterShiftRequest {
                        product_id: Some(Uuid::now_v7()),
                        ..request(dryer, "day")
                    }
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
        let response = usecase
            .handle(
                &actor,
                RegisterShiftRequest {
                    operator_user_id: Some(carlos),
                    product_id: Some(world.soja),
                    ..request(dryer, "day")
                },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.operator_name(carlos), Some("Carlos"));
        assert_eq!(response.labels.product_name(world.soja), Some("Soja"));
    }

    #[tokio::test]
    async fn needs_drying_shift_create_and_a_person_not_a_key() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let usecase = RegisterShiftUseCase::new(world.sources());

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["drying_shift:update"]),
                    request(dryer, "day")
                )
                .await,
            Err(UseCaseError::Forbidden("drying_shift:create"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &integration(world.company_id, &["drying_shift:create"]),
                    request(dryer, "day")
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }
}
