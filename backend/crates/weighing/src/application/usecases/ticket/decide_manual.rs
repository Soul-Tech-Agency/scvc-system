use std::sync::Arc;

use chrono::Utc;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    TicketAliasMap, TicketLabels, TicketSources, approval_json, ensure_harvest_open,
    ensure_note_without_supplies, stock_json, stock_requested,
};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::reason::Reason;

pub const APPROVE_MANUAL_PERMISSION: &str = "manual_ticket:manage";
const CHANGED_MEANWHILE: &str = "Este ticket mudou enquanto você lia. Confira de novo.";

pub enum ManualTicketDecision {
    Approve,
    Refuse { reason: String },
}

pub struct DecideManualTicketRequest {
    pub id: Uuid,
    /// The version the person read: they answer for what they saw.
    pub version: i32,
    pub decision: ManualTicketDecision,
}

pub struct DecideManualTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

/// A responsible person approves or refuses a ticket typed by hand.
pub struct DecideManualTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

fn audited(ticket: &Ticket) -> Value {
    json!({
        "approval": ticket.manual().map(|manual| approval_json(&manual.approval)),
        "stock": stock_json(ticket),
    })
}

impl DecideManualTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DecideManualTicketRequest,
    ) -> Result<DecideManualTicketResponse, UseCaseError> {
        actor.require(APPROVE_MANUAL_PERMISSION)?;
        actor.require("ticket:read")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("user"));
        }

        let company_id = actor.company_id();
        let mut ticket = self
            .ticket_repository
            .find_by_id(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        if ticket.version() != request.version {
            return Err(UseCaseError::Conflict {
                code: "conflict",
                message: CHANGED_MEANWHILE.to_string(),
            });
        }
        let before = audited(&ticket);
        let aliases = TicketAliasMap::load(&self.sources.aliases, company_id, &[&ticket]).await?;
        let links = aliases.links(&ticket);
        let (name, stock_request) = match request.decision {
            ManualTicketDecision::Approve => {
                let stock_request = ticket.approve_manual(user_id, Utc::now(), &links)?;
                if let Some(product_id) = links.product_id {
                    ensure_harvest_open(
                        self.sources.closed_harvests.as_ref(),
                        company_id,
                        product_id,
                        ticket.stock().harvest_id(),
                        ticket.second_weighing_at(),
                    )
                    .await?;
                }
                if stock_request.is_some() {
                    let tickets = self.ticket_repository.as_ref();
                    ensure_note_without_supplies(tickets, actor, &ticket).await?;
                }
                ("weighing.ticket.manual_approved", stock_request)
            }
            ManualTicketDecision::Refuse { reason } => {
                ticket.refuse_manual(user_id, Reason::of_mark(&reason)?, Utc::now())?;
                ("weighing.ticket.manual_refused", None)
            }
        };
        let events: Vec<_> = stock_request
            .map(|request| stock_requested(actor, &ticket, request))
            .into_iter()
            .collect();
        let action = ActionPerformed::new(actor, name, "ticket", ticket.id())
            .before(before)
            .after(audited(&ticket))
            .personal_fields(["/approval/reason"])
            .subject_ids(aliases.partner_ids(&ticket));
        self.ticket_repository
            .save(&ticket, &action, &events)
            .await?;
        let ticket = self
            .ticket_repository
            .find_by_id(company_id, ticket.id())
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;

        let labels = TicketLabels::load(&self.sources, company_id, &[&ticket]).await?;
        Ok(DecideManualTicketResponse {
            data: ticket,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use rust_decimal::Decimal;
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::PartnerType;
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::ports::closed_harvests::HarvestRef;
    use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
    use crate::application::usecases::fixtures::{World, integration, member, owner, system};
    use crate::application::usecases::ticket::register_manual::{
        RegisterManualTicketRequest, RegisterManualTicketUseCase,
    };
    use crate::enterprise::value_objects::manual_discount::ManualDiscountKind;
    use crate::enterprise::value_objects::manual_ticket::ManualApproval;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    const APPROVER: [&str; 2] = [APPROVE_MANUAL_PERMISSION, "ticket:read"];

    fn typed(world: &World) -> RegisterManualTicketRequest {
        RegisterManualTicketRequest {
            retry: None,
            direction: "inbound".to_string(),
            product_id: world.soybean,
            partners: vec![(PartnerType::Producer, world.magno)],
            own_stock: false,
            gross_weight_kg: 45_000,
            tare_weight_kg: 15_000,
            discounts: Vec::new(),
            first_weighing_at: None,
            second_weighing_at: "2026-12-15T09:20:00-03:00".parse().unwrap(),
            tractor_plate: Some("ABC1D23".to_string()),
            trailer_plates: Vec::new(),
            harvest_id: None,
            reason: Some("paper_ticket".to_string()),
            reason_text: None,
            source_document: None,
            weight_confirmed: false,
        }
    }

    async fn create(world: &World, actor: &Actor, request: RegisterManualTicketRequest) -> Ticket {
        let ticket = RegisterManualTicketUseCase::new(world.store.clone(), world.sources())
            .with_clock(Arc::new(|| "2026-12-15T12:00:00-03:00".parse().unwrap()))
            .handle(actor, request)
            .await
            .unwrap()
            .data;
        world.store.ticket(ticket.id()).unwrap()
    }

    async fn waiting(world: &World) -> Ticket {
        create(world, &owner(world.company_id), typed(world)).await
    }

    async fn decide_with(
        world: &World,
        closed: FakeClosedHarvests,
        actor: &Actor,
        ticket: &Ticket,
        decision: ManualTicketDecision,
    ) -> Result<Ticket, UseCaseError> {
        DecideManualTicketUseCase::new(
            world.store.clone(),
            TicketSources {
                closed_harvests: Arc::new(closed),
                ..world.sources()
            },
        )
        .handle(
            actor,
            DecideManualTicketRequest {
                id: ticket.id(),
                version: ticket.version(),
                decision,
            },
        )
        .await
        .map(|response| response.data)
    }

    async fn approve(
        world: &World,
        actor: &Actor,
        ticket: &Ticket,
    ) -> Result<Ticket, UseCaseError> {
        let closed = FakeClosedHarvests::default();
        decide_with(world, closed, actor, ticket, ManualTicketDecision::Approve).await
    }

    async fn refuse(
        world: &World,
        actor: &Actor,
        ticket: &Ticket,
        reason: &str,
    ) -> Result<Ticket, UseCaseError> {
        let decision = ManualTicketDecision::Refuse {
            reason: reason.to_string(),
        };
        decide_with(
            world,
            FakeClosedHarvests::default(),
            actor,
            ticket,
            decision,
        )
        .await
    }

    #[tokio::test]
    async fn a_new_manual_ticket_moves_no_stock_until_a_responsible_person_approves_it() {
        let world = World::new();
        let ticket = waiting(&world).await;
        assert!(ticket.waits_for_approval());
        assert!(world.store.events().is_empty());
        world.store.forget_writes();
        let approver = member(world.company_id, &APPROVER);

        let approved = approve(&world, &approver, &ticket).await.unwrap();

        assert_eq!(approved.stock().status(), StockStatus::Requested);
        let ManualApproval::Approved(decision) = &approved.manual().unwrap().approval else {
            panic!("not approved");
        };
        assert_eq!(Some(decision.user_id), approver.user_id());
        assert_eq!(world.store.published::<TicketStockRequested>().len(), 1);
        assert_eq!(
            world.store.actions()[0].action,
            "weighing.ticket.manual_approved"
        );
    }

    #[tokio::test]
    async fn a_refusal_asks_for_a_reason_keeps_the_ticket_and_moves_no_stock() {
        let world = World::new();
        let ticket = waiting(&world).await;
        let manager = owner(world.company_id);
        world.store.forget_writes();

        assert!(matches!(
            refuse(&world, &manager, &ticket, "  ").await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert!(world.store.actions().is_empty());

        let refused = refuse(&world, &manager, &ticket, "Peso não confere com o papel")
            .await
            .unwrap();

        assert!(refused.is_refused_in_approval());
        assert_eq!(
            refused.manual().unwrap().approval.refusal_reason(),
            Some("Peso não confere com o papel")
        );
        assert!(!refused.is_removed());
        assert!(world.store.events().is_empty());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.manual_refused");
        assert_eq!(action.personal_fields, ["/approval/reason"]);
    }

    #[tokio::test]
    async fn only_the_owner_and_who_has_the_permission_decide() {
        let world = World::new();
        let typist = member(
            world.company_id,
            &["manual_ticket:create", "ticket:read", "ticket:update"],
        );
        let ticket = create(&world, &typist, typed(&world)).await;

        for actor in [
            typist,
            member(world.company_id, &[APPROVE_MANUAL_PERMISSION]),
            integration(world.company_id, &APPROVER),
            system(world.company_id),
            owner(world.company_id).with_assistant_connection(Uuid::now_v7()),
            member(world.company_id, &APPROVER).with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                approve(&world, &actor, &ticket).await,
                Err(UseCaseError::Forbidden(_))
            ));
            assert!(matches!(
                refuse(&world, &actor, &ticket, "Peso errado").await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            approve(&world, &owner(Uuid::now_v7()), &ticket).await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        assert!(world.store.events().is_empty());
        assert!(
            world
                .store
                .ticket(ticket.id())
                .unwrap()
                .waits_for_approval()
        );
    }

    #[tokio::test]
    async fn a_responsible_person_approves_a_ticket_they_typed() {
        let world = World::new();
        let clerk = member(
            world.company_id,
            &[
                "manual_ticket:create",
                APPROVE_MANUAL_PERMISSION,
                "ticket:read",
            ],
        );
        let ticket = create(&world, &clerk, typed(&world)).await;
        assert!(ticket.waits_for_approval());

        assert!(approve(&world, &clerk, &ticket).await.is_ok());
    }

    #[tokio::test]
    async fn the_second_of_two_people_is_refused_and_the_stock_is_asked_once() {
        let world = World::new();
        let ticket = waiting(&world).await;
        let (first, second) = (owner(world.company_id), member(world.company_id, &APPROVER));

        let approved = approve(&world, &first, &ticket).await.unwrap();

        assert!(matches!(
            approve(&world, &second, &ticket).await,
            Err(UseCaseError::Conflict {
                code: "conflict",
                ..
            })
        ));
        assert!(matches!(
            refuse(&world, &second, &ticket, "Peso errado").await,
            Err(UseCaseError::Conflict { .. })
        ));
        assert!(matches!(
            approve(&world, &second, &approved).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "manual_ticket_not_waiting",
                ..
            }))
        ));
        assert_eq!(world.store.published::<TicketStockRequested>().len(), 1);
    }

    #[tokio::test]
    async fn a_failed_save_approves_nothing() {
        let world = World::new();
        let ticket = waiting(&world).await;
        world.store.fail_saves_of(ticket.id());

        assert!(matches!(
            approve(&world, &owner(world.company_id), &ticket).await,
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
        assert!(world.store.events().is_empty());
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
    }

    #[tokio::test]
    async fn the_stock_takes_the_weight_after_the_discounts() {
        let world = World::new();
        let ticket = create(
            &world,
            &owner(world.company_id),
            RegisterManualTicketRequest {
                discounts: vec![(ManualDiscountKind::Moisture, Decimal::from(4))],
                ..typed(&world)
            },
        )
        .await;

        approve(&world, &owner(world.company_id), &ticket)
            .await
            .unwrap();

        let events = world.store.published::<TicketStockRequested>();
        assert_eq!(events[0].quantity_grams, 28_800_000);
    }

    #[tokio::test]
    async fn a_load_of_a_closed_harvest_is_not_approved_and_keeps_waiting() {
        let world = World::new();
        let ticket = waiting(&world).await;
        let closed = FakeClosedHarvests::default().with(
            world.company_id,
            world.soybean,
            (
                NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
            ),
            HarvestRef {
                id: world.harvest,
                name: "Soja 2026/27".to_string(),
            },
        );
        let manager = owner(world.company_id);

        assert!(matches!(
            decide_with(
                &world,
                closed,
                &manager,
                &ticket,
                ManualTicketDecision::Approve
            )
            .await,
            Err(UseCaseError::Refused {
                code: "manual_ticket_harvest_closed",
                ..
            })
        ));
        assert!(world.store.events().is_empty());
        let kept = world.store.ticket(ticket.id()).unwrap();
        assert!(kept.waits_for_approval());
        assert!(
            refuse(&world, &manager, &kept, "Safra fechada")
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_approval_in_a_closed_month_waits_for_the_month_and_is_not_asked_again() {
        let world = World::new();
        let ticket = waiting(&world).await;
        approve(&world, &owner(world.company_id), &ticket)
            .await
            .unwrap();

        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("period_closed");
        });

        let mut held = world.store.ticket(ticket.id()).unwrap();
        assert!(held.awaits_open_month());
        assert!(held.ensure_repostable().is_ok());
        assert_eq!(held.manual().unwrap().approval.as_str(), "approved");
        let aliases = TicketAliasMap::load(&world.aliases(), world.company_id, &[&held])
            .await
            .unwrap();
        let links = aliases.links(&held);
        assert!(held.repost(None, &links).unwrap().is_some());
    }

    #[tokio::test]
    async fn the_harvest_chosen_and_sem_safra_are_kept_by_the_approval() {
        let world = World::new();
        let chosen = create(
            &world,
            &owner(world.company_id),
            RegisterManualTicketRequest {
                harvest_id: Some(world.harvest),
                ..typed(&world)
            },
        )
        .await;
        let without = waiting(&world).await;
        world.store.update_ticket(without.id(), |ticket| {
            ticket.choose_without_harvest(true).unwrap();
        });
        let without = world.store.ticket(without.id()).unwrap();

        for ticket in [&chosen, &without] {
            let approved = approve(&world, &owner(world.company_id), ticket)
                .await
                .unwrap();
            assert_eq!(approved.stock().harvest_id(), ticket.stock().harvest_id());
            assert_eq!(
                approved.stock().without_harvest(),
                ticket.stock().without_harvest()
            );
        }
        assert!(without.stock().without_harvest());
        let events = world.store.published::<TicketStockRequested>();
        assert_eq!(events[0].harvest_id, Some(world.harvest));
        assert_eq!(events[1].harvest_id, None);
    }

    #[tokio::test]
    async fn a_ticket_not_waiting_has_nothing_to_decide() {
        let world = World::new().linked();
        let scale_ticket = world.ticket_in(StockStatus::Rejected).await;
        let scale_ticket = world.store.ticket(scale_ticket.id()).unwrap();

        assert!(matches!(
            approve(&world, &owner(world.company_id), &scale_ticket).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "manual_ticket_not_waiting",
                ..
            }))
        ));
    }
}
