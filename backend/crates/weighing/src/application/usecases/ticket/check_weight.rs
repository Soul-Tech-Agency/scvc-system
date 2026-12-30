use std::sync::Arc;

use chrono::Utc;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketAliasMap, TicketLabels, TicketSources};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;

pub struct CheckWeightRequest {
    pub id: Uuid,
    pub gross_weight_kg: i32,
}

pub struct CheckWeightResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct CheckWeightUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

/// The check of the weight the ticket has now, as the audit keeps it, `null` without one.
pub fn weight_check_json(ticket: &Ticket) -> Value {
    json!(ticket.weight_check().map(|check| json!({
        "at": check.at,
        "user_id": check.user_id,
        "gross_weight_kg": check.gross_weight_kg,
    })))
}

impl CheckWeightUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CheckWeightRequest,
    ) -> Result<CheckWeightResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let before = json!({ "weight_check": weight_check_json(&ticket) });
        ticket.check_weight(user_id, request.gross_weight_kg, Utc::now())?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let action = ActionPerformed::new(
            actor,
            "weighing.ticket.weight_checked",
            "ticket",
            ticket.id(),
        )
        .before(before)
        .after(json!({ "weight_check": weight_check_json(&ticket) }))
        .subject_ids(aliases.partner_ids(&ticket));
        let ticket = self
            .ticket_repository
            .save(&ticket, &action, &[])
            .await?
            .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(CheckWeightResponse {
            data: ticket,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::ticket::register::RegisterTicketRequest;
    use crate::enterprise::entities::ticket::TicketChanges;
    use crate::enterprise::value_objects::reason::Reason;

    async fn heavy(world: &World, gross_weight_kg: i32) -> Ticket {
        world
            .import_request(RegisterTicketRequest {
                gross_weight_kg,
                ..world.request()
            })
            .await
    }

    async fn check(
        world: &World,
        actor: &Actor,
        id: Uuid,
        gross_weight_kg: i32,
    ) -> Result<Ticket, UseCaseError> {
        CheckWeightUseCase::new(world.store.clone(), world.sources())
            .handle(
                actor,
                CheckWeightRequest {
                    id,
                    gross_weight_kg,
                },
            )
            .await
            .map(|response| response.data)
    }

    fn refused_with(result: Result<Ticket, UseCaseError>, expected: &str) -> bool {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if code == expected
        )
    }

    fn reweigh(ticket: &mut Ticket, gross_weight_kg: i32) {
        ticket
            .correct(
                Uuid::now_v7(),
                Reason::new("Conferido no papel").unwrap(),
                TicketChanges {
                    gross_weight_kg: Some(gross_weight_kg),
                    ..Default::default()
                },
            )
            .unwrap();
    }

    #[tokio::test]
    async fn every_weight_is_accepted_and_from_60_tonnes_it_only_waits_for_a_check() {
        let world = World::new();
        let light = world.import(&owner(world.company_id)).await;
        for (gross, waits) in [
            (59_999, false),
            (60_000, true),
            (100_000, true),
            (100_001, true),
            (900_000, true),
        ] {
            let world = World::new();
            let ticket = heavy(&world, gross).await;
            assert_eq!(ticket.weight_check_waits(), waits, "{gross}");
            assert_eq!(ticket.stock().status(), light.stock().status(), "{gross}");
        }
    }

    #[tokio::test]
    async fn the_check_keeps_who_when_and_the_weight_and_leaves_the_stock_alone() {
        let world = World::new();
        let ticket = heavy(&world, 62_000).await;
        world.store.forget_writes();
        let clerk = member(world.company_id, &["ticket:update"]);

        let checked = check(&world, &clerk, ticket.id(), 62_000).await.unwrap();

        assert!(!checked.weight_check_waits());
        assert_eq!(checked.stock(), ticket.stock());
        let stored = world.store.ticket(ticket.id()).unwrap();
        let saved = stored.weight_check().unwrap();
        assert_eq!(Some(saved.user_id), clerk.user_id());
        assert_eq!(saved.gross_weight_kg, 62_000);
        assert_eq!(
            world.store.actions()[0].action,
            "weighing.ticket.weight_checked"
        );
        assert!(world.store.events().is_empty());
        assert!(refused_with(
            check(&world, &clerk, ticket.id(), 62_000).await,
            "weight_check_not_waiting"
        ));
    }

    #[tokio::test]
    async fn a_weight_changed_meanwhile_is_not_checked_by_who_saw_the_old_one() {
        let world = World::new();
        let ticket = heavy(&world, 62_000).await;
        let manager = owner(world.company_id);
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
            reweigh(ticket, 72_000);
        });

        assert!(refused_with(
            check(&world, &manager, ticket.id(), 62_000).await,
            "weight_changed"
        ));
        assert!(
            world
                .store
                .ticket(ticket.id())
                .unwrap()
                .weight_check_waits()
        );
    }

    #[tokio::test]
    async fn a_new_heavy_weight_waits_again_and_a_plate_does_not() {
        let world = World::new();
        let ticket = heavy(&world, 62_000).await;
        let mut checked = check(&world, &owner(world.company_id), ticket.id(), 62_000)
            .await
            .unwrap();
        checked.record_rejected("insufficient_stock");

        checked
            .correct(
                Uuid::now_v7(),
                Reason::new("Código errado").unwrap(),
                TicketChanges {
                    scale_code: Some("48299".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(!checked.weight_check_waits());

        reweigh(&mut checked, 72_000);
        assert!(checked.weight_check_waits());
        reweigh(&mut checked, 40_000);
        assert!(!checked.weight_check_waits());
        assert!(!checked.has_heavy_weight());
    }

    #[tokio::test]
    async fn needs_the_permission_a_person_and_the_same_company() {
        let world = World::new();
        let ticket = heavy(&world, 62_000).await;

        for actor in [
            member(world.company_id, &["ticket:read"]),
            integration(world.company_id, &["ticket:update"]),
        ] {
            assert!(matches!(
                check(&world, &actor, ticket.id(), 62_000).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            check(&world, &owner(Uuid::now_v7()), ticket.id(), 62_000).await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        let light = World::new();
        let ticket = light.import(&owner(light.company_id)).await;
        assert!(refused_with(
            check(
                &light,
                &owner(light.company_id),
                ticket.id(),
                ticket.gross_weight_kg()
            )
            .await,
            "weight_check_not_waiting"
        ));
    }
}
