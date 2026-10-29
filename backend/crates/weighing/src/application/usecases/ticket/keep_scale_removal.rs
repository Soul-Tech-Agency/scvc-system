use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketAliasMap, TicketLabels, TicketSources, scale_removal_json};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::weights::moment;

pub struct KeepScaleRemovalRequest {
    pub id: Uuid,
}

pub struct KeepScaleRemovalResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct KeepScaleRemovalUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl KeepScaleRemovalUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: KeepScaleRemovalRequest,
    ) -> Result<KeepScaleRemovalResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let (before, after) = ticket.keep_scale_removal(user_id, moment(Utc::now()))?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let action = ActionPerformed::new(
            actor,
            "weighing.ticket.scale_removal_kept",
            "ticket",
            ticket.id(),
        )
        .before(scale_removal_json(&before))
        .after(scale_removal_json(&after))
        .subject_ids(aliases.partner_ids(&ticket));
        self.ticket_repository
            .keep_scale_removal(&ticket, &after, &action)
            .await?;

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(KeepScaleRemovalResponse {
            data: ticket,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::enterprise::entities::scale_removal::ScaleRemovalStatus;

    fn usecase(world: &World) -> KeepScaleRemovalUseCase {
        KeepScaleRemovalUseCase::new(world.store.clone(), world.sources())
    }

    async fn with_open_alert() -> (World, Uuid) {
        let world = World::new();
        let id = world.import(&owner(world.company_id)).await.id();
        world.store.update_ticket(id, |ticket| {
            let step = ticket
                .report_presence(
                    &crate::enterprise::value_objects::presence::PresenceReport::new(
                        Some(false),
                        Some(&(Utc::now() - Duration::seconds(30)).to_rfc3339()),
                        None,
                    )
                    .unwrap()
                    .settle(Utc::now())
                    .unwrap(),
                    Utc::now(),
                )
                .unwrap();
            ticket.apply_presence(&step);
        });
        world.store.forget_writes();
        (world, id)
    }

    #[tokio::test]
    async fn keeping_clears_the_alert_with_who_and_when_and_audits_it() {
        let (world, id) = with_open_alert().await;
        let actor = member(world.company_id, &["ticket:update"]);

        let kept = usecase(&world)
            .handle(&actor, KeepScaleRemovalRequest { id })
            .await
            .unwrap()
            .data;

        let removal = kept.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), Some(ScaleRemovalStatus::Kept));
        assert_eq!(removal.kept_by_user_id(), actor.user_id());
        let stored = world.store.ticket(id).unwrap();
        assert_eq!(stored.version(), 1);
        assert_eq!(
            stored.pending_scale_removal().unwrap().status(),
            Some(ScaleRemovalStatus::Kept)
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.ticket.scale_removal_kept");
        assert_eq!(
            actions[0].before.as_ref().unwrap()["kept_at"],
            serde_json::Value::Null
        );
        assert!(actions[0].after.as_ref().unwrap()["kept_at"].is_string());
        assert!(actions[0].personal_fields.is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn keeping_needs_an_open_alert() {
        let (world, id) = with_open_alert().await;
        let actor = owner(world.company_id);
        usecase(&world)
            .handle(&actor, KeepScaleRemovalRequest { id })
            .await
            .unwrap();

        let again = usecase(&world)
            .handle(&actor, KeepScaleRemovalRequest { id })
            .await;

        assert!(matches!(
            again,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "scale_removal_not_open",
                ..
            }))
        ));
        let clean = World::new();
        let clean_id = clean.import(&owner(clean.company_id)).await.id();
        assert!(matches!(
            usecase(&clean)
                .handle(
                    &owner(clean.company_id),
                    KeepScaleRemovalRequest { id: clean_id }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "scale_removal_not_open",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_users_with_ticket_update_may_keep_and_never_an_integration_key() {
        let (world, id) = with_open_alert().await;
        let request = || KeepScaleRemovalRequest { id };

        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &["ticket:read"]), request())
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["ticket:update"]),
                    request()
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn another_company_and_a_removed_ticket_are_not_found() {
        let (world, id) = with_open_alert().await;

        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), KeepScaleRemovalRequest { id })
                .await,
            Err(UseCaseError::NotFound(_))
        ));
        world
            .store
            .update_ticket(id, |ticket| ticket.remove().unwrap());
        assert!(matches!(
            usecase(&world)
                .handle(&owner(world.company_id), KeepScaleRemovalRequest { id })
                .await,
            Err(UseCaseError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn an_alert_that_came_back_meanwhile_conflicts() {
        let (world, id) = with_open_alert().await;
        let actor = owner(world.company_id);
        let loaded = world.store.ticket(id).unwrap();
        world.store.update_ticket(id, |ticket| {
            let mut removal = ticket.pending_scale_removal().unwrap().clone();
            removal.give_back(Utc::now()).unwrap();
            ticket.restore_removals_for_test(vec![removal]);
        });
        drop(loaded);

        let result = usecase(&world)
            .handle(&actor, KeepScaleRemovalRequest { id })
            .await;

        assert!(matches!(result, Err(UseCaseError::Domain(_))));
    }
}
