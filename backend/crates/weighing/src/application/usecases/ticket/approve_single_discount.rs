use std::sync::Arc;

use chrono::Utc;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketAliasMap, TicketLabels, TicketSources};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::reason::Reason;

pub struct ApproveSingleDiscountRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct ApproveSingleDiscountResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct ApproveSingleDiscountUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

fn approval_json(ticket: &Ticket) -> Value {
    json!({
        "single_discount_approval": ticket.single_discount_approval().map(|approval| json!({
            "at": approval.at,
            "user_id": approval.user_id,
            "reason": approval.reason,
        })),
    })
}

impl ApproveSingleDiscountUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ApproveSingleDiscountRequest,
    ) -> Result<ApproveSingleDiscountResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let reason = Reason::of_mark(&request.reason)?;
        let before = approval_json(&ticket);
        let expects_discounts = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket])
            .await?
            .expects_discounts(&ticket);
        ticket.approve_single_discount(user_id, reason, Utc::now(), expects_discounts)?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let action = ActionPerformed::new(
            actor,
            "weighing.ticket.single_discount_approved",
            "ticket",
            ticket.id(),
        )
        .before(before)
        .after(approval_json(&ticket))
        .personal_fields(vec!["/single_discount_approval/reason".to_string()])
        .subject_ids(aliases.partner_ids(&ticket));
        let ticket = self
            .ticket_repository
            .save(&ticket, &action, &[])
            .await?
            .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(ApproveSingleDiscountResponse {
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
    use crate::application::usecases::ticket::register::{
        ImportedDiscountRequest, RegisterTicketRequest,
    };
    use crate::enterprise::entities::ticket::TicketChanges;

    fn kinds(world: &World, weights: &[i64]) -> RegisterTicketRequest {
        RegisterTicketRequest {
            discounts: weights
                .iter()
                .enumerate()
                .map(|(index, weight)| ImportedDiscountRequest {
                    external_id: (index + 1).to_string(),
                    name: format!("Desconto {index}"),
                    measured_value: None,
                    discount_percentage: None,
                    weight_kg: (*weight).into(),
                })
                .collect(),
            ..world.request()
        }
    }

    async fn approve(
        world: &World,
        actor: &Actor,
        id: Uuid,
        reason: &str,
    ) -> Result<Ticket, UseCaseError> {
        ApproveSingleDiscountUseCase::new(world.store.clone(), world.sources())
            .handle(
                actor,
                ApproveSingleDiscountRequest {
                    id,
                    reason: reason.to_string(),
                },
            )
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn only_an_inbound_ticket_with_one_kind_above_zero_waits_and_the_stock_does_not() {
        for (weights, waits) in [
            (&[540][..], true),
            (&[540, 0][..], true),
            (&[540, 120][..], false),
            (&[0][..], false),
            (&[][..], false),
        ] {
            let world = World::new();
            let ticket = world.import_request(kinds(&world, weights)).await;
            assert_eq!(ticket.discount_check_waits(false), waits, "{weights:?}");
        }
        let world = World::new();
        let outbound = world
            .import_request(RegisterTicketRequest {
                direction: "outbound".to_string(),
                ..kinds(&world, &[540])
            })
            .await;
        assert!(!outbound.discount_check_waits(false));
        let world = World::new();
        let one = world.import_request(kinds(&world, &[540])).await;
        let world = World::new();
        let two = world.import_request(kinds(&world, &[540, 120])).await;
        assert_eq!(one.stock().status(), two.stock().status());
    }

    fn without_discount(world: &World) -> RegisterTicketRequest {
        RegisterTicketRequest {
            discounts: Vec::new(),
            ..world.request()
        }
    }

    async fn expects(world: &World, ticket: &Ticket) -> bool {
        TicketLabels::load(&world.sources(), world.company_id, &[ticket])
            .await
            .unwrap()
            .expects_discounts(ticket)
    }

    #[tokio::test]
    async fn an_entry_of_soybean_without_discount_waits_is_approved_and_never_blocks_the_stock() {
        let world = World::new().linked();
        let ticket = world.import_request(without_discount(&world)).await;
        assert!(expects(&world, &ticket).await);
        assert!(ticket.discount_check_waits(true));
        assert_eq!(
            ticket.stock().status(),
            crate::enterprise::value_objects::stock_status::StockStatus::Requested
        );

        let approved = approve(
            &world,
            &member(world.company_id, &["ticket:update"]),
            ticket.id(),
            "Grão seco e limpo",
        )
        .await
        .unwrap();

        assert!(!approved.discount_check_waits(true));
        assert_eq!(approved.stock().status(), ticket.stock().status());
    }

    #[tokio::test]
    async fn no_discount_is_no_warning_on_an_exit_another_product_or_out_of_the_stock() {
        let unlinked = World::new();
        let ticket = unlinked.import_request(without_discount(&unlinked)).await;
        assert!(!expects(&unlinked, &ticket).await);
        assert!(matches!(
            approve(
                &unlinked,
                &owner(unlinked.company_id),
                ticket.id(),
                "Sem vínculo"
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "single_discount_not_waiting",
                ..
            }))
        ));

        let world = World::new().linked();
        let outbound = world
            .import_request(RegisterTicketRequest {
                direction: "outbound".to_string(),
                ..without_discount(&world)
            })
            .await;
        assert!(!outbound.discount_check_waits(true));
        let world = World::new().linked();
        let avulsa = world
            .import_request(RegisterTicketRequest {
                third_party: true,
                ..without_discount(&world)
            })
            .await;
        assert!(!avulsa.discount_check_waits(true));
    }

    #[tokio::test]
    async fn the_approval_keeps_who_when_and_why_and_ends_the_warning() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        world.store.forget_writes();
        let clerk = member(world.company_id, &["ticket:update"]);

        let approved = approve(&world, &clerk, ticket.id(), "  Só umidade mesmo ")
            .await
            .unwrap();

        assert!(!approved.discount_check_waits(false));
        assert_eq!(approved.stock().status(), ticket.stock().status());
        let stored = world.store.ticket(ticket.id()).unwrap();
        let approval = stored.single_discount_approval().unwrap();
        assert_eq!(Some(approval.user_id), clerk.user_id());
        assert_eq!(approval.reason, "Só umidade mesmo");
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.single_discount_approved");
        assert_eq!(
            action.personal_fields,
            ["/single_discount_approval/reason".to_string()]
        );
        assert!(matches!(
            approve(&world, &clerk, ticket.id(), "De novo").await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "single_discount_not_waiting",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_warning_comes_back_only_when_the_weight_of_a_discount_changes() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        let mut approved = approve(
            &world,
            &owner(world.company_id),
            ticket.id(),
            "Só umidade mesmo",
        )
        .await
        .unwrap();
        approved.record_rejected("insufficient_stock");
        let reason = || Reason::new("Conferido no papel").unwrap();
        let user_id = Uuid::now_v7();

        approved
            .correct(
                user_id,
                reason(),
                TicketChanges {
                    scale_code: Some("48299".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(!approved.discount_check_waits(false));

        let other = world.import_request(RegisterTicketRequest {
            external_id: "9002".to_string(),
            ..kinds(&world, &[300])
        });
        let discounts = other.await.discounts().to_vec();
        approved
            .correct(
                user_id,
                reason(),
                TicketChanges {
                    discounts: Some(discounts),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(approved.discount_check_waits(false));
    }

    #[tokio::test]
    async fn needs_a_description_the_permission_a_person_and_the_same_company() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        let manager = owner(world.company_id);

        for reason in ["", "   ", "ab"] {
            assert!(matches!(
                approve(&world, &manager, ticket.id(), reason).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
        for actor in [
            member(world.company_id, &["ticket:read"]),
            integration(world.company_id, &["ticket:update"]),
        ] {
            assert!(matches!(
                approve(&world, &actor, ticket.id(), "Só umidade mesmo").await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            approve(&world, &owner(Uuid::now_v7()), ticket.id(), "Só umidade").await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        assert!(
            world
                .store
                .ticket(ticket.id())
                .unwrap()
                .discount_check_waits(false)
        );
    }
}
