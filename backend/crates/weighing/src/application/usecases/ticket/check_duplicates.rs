use std::sync::Arc;

use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::{Actor, UseCaseError};

use super::register_manual::MANUAL_TICKET_PERMISSION;
use crate::application::repositories::traits::ticket_repository::{
    DuplicateMatch, TicketRepository,
};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::plate::Plate;

pub struct CheckManualDuplicatesRequest {
    pub tractor_plate: Option<String>,
    pub direction: String,
    pub second_weighing_at: DateTime<Utc>,
}

pub struct DuplicateCheck {
    pub count: i64,
    pub matches: Option<Vec<DuplicateMatch>>,
}

pub struct CheckManualDuplicatesResponse {
    pub data: DuplicateCheck,
}

pub struct CheckManualDuplicatesUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl CheckManualDuplicatesUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CheckManualDuplicatesRequest,
    ) -> Result<CheckManualDuplicatesResponse, UseCaseError> {
        actor.require(MANUAL_TICKET_PERMISSION)?;
        actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        let direction = request.direction.parse::<Direction>()?;
        let plate = request
            .tractor_plate
            .as_deref()
            .map(|plate| Plate::parse("tractor_plate", plate))
            .transpose()?
            .flatten();
        let reads_tickets = actor.has("ticket:read");
        let Some(plate) = plate else {
            return Ok(CheckManualDuplicatesResponse {
                data: DuplicateCheck {
                    count: 0,
                    matches: reads_tickets.then(Vec::new),
                },
            });
        };
        let day = request
            .second_weighing_at
            .with_timezone(&Sao_Paulo)
            .date_naive();
        let found = self
            .ticket_repository
            .duplicates(actor.company_id(), direction, &plate, day)
            .await?;
        tracing::info!(count = found.count, "manual ticket duplicate check");
        Ok(CheckManualDuplicatesResponse {
            data: DuplicateCheck {
                count: found.count,
                matches: reads_tickets.then_some(found.matches),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, integration, member, moment, owner, request, system,
    };
    use crate::application::usecases::ticket::register::{
        RegisterTicketRequest, RegisterTicketUseCase,
    };

    fn usecase(world: &World) -> CheckManualDuplicatesUseCase {
        CheckManualDuplicatesUseCase::new(world.store.clone())
    }

    fn check(at: &str, plate: Option<&str>) -> CheckManualDuplicatesRequest {
        CheckManualDuplicatesRequest {
            tractor_plate: plate.map(str::to_string),
            direction: "inbound".to_string(),
            second_weighing_at: moment(at),
        }
    }

    async fn import_at(world: &World, external_id: &str, at: &str) -> Uuid {
        RegisterTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &integration(world.company_id, &["ticket:create"]),
                RegisterTicketRequest {
                    external_id: external_id.to_string(),
                    scale_code: format!("C{external_id}"),
                    first_weighing_at: moment(at) - Duration::minutes(10),
                    second_weighing_at: moment(at),
                    ..request(world.scale.id())
                },
            )
            .await
            .unwrap()
            .data
            .id()
    }

    #[tokio::test]
    async fn the_same_plate_direction_and_brasilia_day_match_with_codes_for_a_ticket_reader() {
        let world = World::new();
        let id = import_at(&world, "1", "2026-10-13T08:00:00-03:00").await;

        let answer = usecase(&world)
            .handle(
                &member(world.company_id, &["manual_ticket:create", "ticket:read"]),
                check("2026-10-13T17:00:00-03:00", Some("abc-1d23")),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(answer.count, 1);
        let matches = answer.matches.unwrap();
        assert_eq!(matches[0].id, id);
        assert_eq!(matches[0].code, "C1");
        assert!(!matches[0].manual);
    }

    #[tokio::test]
    async fn without_ticket_read_only_the_count_is_answered() {
        let world = World::new();
        import_at(&world, "1", "2026-10-13T08:00:00-03:00").await;

        let answer = usecase(&world)
            .handle(
                &member(world.company_id, &["manual_ticket:create"]),
                check("2026-10-13T17:00:00-03:00", Some("ABC1D23")),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(answer.count, 1);
        assert!(answer.matches.is_none());
    }

    #[tokio::test]
    async fn the_brasilia_day_decides_around_midnight() {
        let world = World::new();
        import_at(&world, "1", "2026-10-13T23:30:00-03:00").await;
        import_at(&world, "2", "2026-10-14T00:30:00-03:00").await;
        let actor = owner(world.company_id);

        let late = usecase(&world)
            .handle(&actor, check("2026-10-13T10:00:00-03:00", Some("ABC1D23")))
            .await
            .unwrap()
            .data;
        let early = usecase(&world)
            .handle(&actor, check("2026-10-14T10:00:00-03:00", Some("ABC1D23")))
            .await
            .unwrap()
            .data;

        assert_eq!(late.count, 1);
        assert_eq!(late.matches.unwrap()[0].code, "C1");
        assert_eq!(early.count, 1);
        assert_eq!(early.matches.unwrap()[0].code, "C2");
    }

    #[tokio::test]
    async fn another_direction_a_removed_ticket_or_another_company_never_match() {
        let world = World::new();
        let removed = import_at(&world, "1", "2026-10-13T08:00:00-03:00").await;
        world.store.update_ticket(removed, |ticket| {
            ticket.remove().unwrap();
        });
        import_at(&world, "2", "2026-10-13T09:00:00-03:00").await;
        let actor = owner(world.company_id);

        let outbound = usecase(&world)
            .handle(
                &actor,
                CheckManualDuplicatesRequest {
                    direction: "outbound".to_string(),
                    ..check("2026-10-13T17:00:00-03:00", Some("ABC1D23"))
                },
            )
            .await
            .unwrap()
            .data;
        let inbound = usecase(&world)
            .handle(&actor, check("2026-10-13T17:00:00-03:00", Some("ABC1D23")))
            .await
            .unwrap()
            .data;
        let other_company = usecase(&world)
            .handle(
                &owner(Uuid::now_v7()),
                check("2026-10-13T17:00:00-03:00", Some("ABC1D23")),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(outbound.count, 0);
        assert_eq!(inbound.count, 1);
        assert_eq!(inbound.matches.unwrap()[0].code, "C2");
        assert_eq!(other_company.count, 0);
    }

    #[tokio::test]
    async fn without_a_plate_the_count_is_zero() {
        let world = World::new();
        import_at(&world, "1", "2026-10-13T08:00:00-03:00").await;

        for plate in [None, Some(" - ")] {
            let answer = usecase(&world)
                .handle(
                    &owner(world.company_id),
                    check("2026-10-13T17:00:00-03:00", plate),
                )
                .await
                .unwrap()
                .data;
            assert_eq!(answer.count, 0);
        }
    }

    #[tokio::test]
    async fn a_key_a_member_without_the_permission_and_the_system_are_refused() {
        let world = World::new();
        for actor in [
            integration(world.company_id, &["manual_ticket:create", "ticket:read"]),
            member(world.company_id, &["ticket:create", "ticket:read"]),
            system(world.company_id),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, check("2026-10-13T17:00:00-03:00", Some("ABC1D23")))
                    .await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
    }

    #[tokio::test]
    async fn an_invalid_plate_is_refused_without_echoing_it() {
        let world = World::new();
        let plate = "Q".repeat(201);

        let error = usecase(&world)
            .handle(
                &owner(world.company_id),
                check("2026-10-13T17:00:00-03:00", Some(&plate)),
            )
            .await
            .err()
            .unwrap();

        assert!(!error.to_string().contains("QQQ"));
        assert!(matches!(
            error,
            UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "tractor_plate",
                ..
            })
        ));
    }
}
