use std::collections::HashSet;
use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::open_ticket_repository::OpenTicketRepository;
use crate::application::usecases::require_scale_sender;
use crate::enterprise::value_objects::open_ticket::{OpenTicket, OpenTicketDraft};
use crate::enterprise::value_objects::weights::moment;

pub const MAX_OPEN_TICKETS: usize = 200;

pub struct ReportOpenTicketsRequest {
    pub scale_id: Uuid,
    pub tickets: Vec<OpenTicketDraft>,
}

pub struct ReportOpenTicketsUseCase {
    open_ticket_repository: Arc<dyn OpenTicketRepository>,
}

fn invalid_list(message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field: "tickets",
        message: message.to_string(),
    })
}

impl ReportOpenTicketsUseCase {
    pub fn new(open_ticket_repository: Arc<dyn OpenTicketRepository>) -> Self {
        Self {
            open_ticket_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReportOpenTicketsRequest,
    ) -> Result<(), UseCaseError> {
        require_scale_sender(actor)?;
        if request.tickets.len() > MAX_OPEN_TICKETS {
            return Err(invalid_list(
                "Envie no máximo 200 tickets em andamento por balança.",
            ));
        }
        let tickets = request
            .tickets
            .into_iter()
            .map(OpenTicket::new)
            .collect::<Result<Vec<_>, _>>()?;
        let mut seen = HashSet::new();
        if !tickets
            .iter()
            .all(|ticket| seen.insert(ticket.external_id.as_str()))
        {
            return Err(invalid_list("O mesmo ticket aparece mais de uma vez."));
        }

        let replaced = self
            .open_ticket_repository
            .replace(
                actor.company_id(),
                request.scale_id,
                &tickets,
                moment(Utc::now()),
            )
            .await?;
        if replaced {
            Ok(())
        } else {
            Err(UseCaseError::NotFound("scale"))
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use shared_kernel::PageRequest;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::ticket::decide_manual::APPROVE_MANUAL_PERMISSION;

    fn usecase(world: &World) -> ReportOpenTicketsUseCase {
        ReportOpenTicketsUseCase::new(world.store.clone())
    }

    fn drafts(ids: &[&str]) -> Vec<OpenTicketDraft> {
        ids.iter()
            .map(|id| OpenTicketDraft {
                external_id: id.to_string(),
                situation: "weighing".to_string(),
                ..OpenTicketDraft::default()
            })
            .collect()
    }

    async fn report(world: &World, company_id: Uuid, ids: &[&str]) -> Result<(), UseCaseError> {
        usecase(world)
            .handle(
                &integration(company_id, &["ticket:create"]),
                ReportOpenTicketsRequest {
                    scale_id: world.scale.id(),
                    tickets: drafts(ids),
                },
            )
            .await
    }

    async fn stored(world: &World) -> Vec<String> {
        OpenTicketRepository::list(
            world.store.as_ref(),
            world.company_id,
            None,
            DateTime::UNIX_EPOCH,
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap()
        .items
        .into_iter()
        .map(|entry| entry.ticket.external_id)
        .collect()
    }

    #[tokio::test]
    async fn a_new_report_takes_the_place_of_the_last_one_and_writes_nothing_else() {
        let world = World::new();

        report(&world, world.company_id, &["1", "2"]).await.unwrap();
        assert_eq!(stored(&world).await, ["1", "2"]);
        report(&world, world.company_id, &["2", "3"]).await.unwrap();
        assert_eq!(stored(&world).await, ["2", "3"]);
        report(&world, world.company_id, &[]).await.unwrap();
        assert!(stored(&world).await.is_empty());

        assert!(world.store.tickets().is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn refuses_a_repeated_ticket_and_a_list_too_long_keeping_the_last_report() {
        let world = World::new();
        report(&world, world.company_id, &["1"]).await.unwrap();
        let many: Vec<String> = (0..=MAX_OPEN_TICKETS).map(|id| id.to_string()).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();

        for ids in [&["2", " 2 "][..], &many[..]] {
            assert!(matches!(
                report(&world, world.company_id, ids).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "tickets",
                    ..
                }))
            ));
        }
        assert_eq!(stored(&world).await, ["1"]);
    }

    #[tokio::test]
    async fn requires_ticket_create_and_a_scale_of_the_company() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["ticket:read"]),
                    ReportOpenTicketsRequest {
                        scale_id: world.scale.id(),
                        tickets: Vec::new(),
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:create"))
        ));
        assert!(matches!(
            report(&world, Uuid::now_v7(), &["1"]).await,
            Err(UseCaseError::NotFound("scale"))
        ));
        assert!(stored(&world).await.is_empty());
    }

    #[tokio::test]
    async fn a_person_sends_the_list_only_with_the_approver_s_permission() {
        let world = World::new();
        report(&world, world.company_id, &["1"]).await.unwrap();
        let sent_by = async |actor: Actor| {
            usecase(&world)
                .handle(
                    &actor,
                    ReportOpenTicketsRequest {
                        scale_id: world.scale.id(),
                        tickets: Vec::new(),
                    },
                )
                .await
        };

        assert!(matches!(
            sent_by(member(world.company_id, &["ticket:create"])).await,
            Err(UseCaseError::Forbidden(APPROVE_MANUAL_PERMISSION))
        ));
        assert_eq!(stored(&world).await, ["1"]);
        assert!(sent_by(owner(world.company_id)).await.is_ok());
        assert!(
            sent_by(member(
                world.company_id,
                &["ticket:create", APPROVE_MANUAL_PERMISSION]
            ))
            .await
            .is_ok()
        );
        assert!(stored(&world).await.is_empty());
    }
}
