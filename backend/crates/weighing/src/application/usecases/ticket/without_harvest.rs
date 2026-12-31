use std::collections::HashSet;
use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::text::harvest_text;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError, root_cause};
use uuid::Uuid;

use super::register_manual::MANUAL_APPROVAL_ACTIVE;
use super::{
    MANUAL_TICKET_HARVEST_CLOSED, TicketAliasMap, TicketSources, ensure_harvest_open, rule,
};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::direction::Direction;

/// Off in the release that teaches `inventory` to read `TicketStockRequested.without_harvest`: a
/// version before it ignores the field and picks a harvest. On only in a later release.
pub const WITHOUT_HARVEST_ACTIVE: bool = false;
pub const MAX_TICKETS: usize = 100;

pub struct ChooseWithoutHarvestRequest {
    pub ticket_ids: Vec<Uuid>,
    pub without_harvest: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketRefusal {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketChoice {
    pub ticket_id: Uuid,
    /// `None` when no such ticket is in the company.
    pub scale_code: Option<String>,
    pub refusal: Option<TicketRefusal>,
}

pub struct ChooseWithoutHarvestUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    active: bool,
    approval_active: bool,
}

fn choice_json(ticket: &Ticket) -> Value {
    json!({
        "harvest_id": ticket.stock().harvest_id(),
        "without_harvest": ticket.stock().without_harvest(),
    })
}

/// The refusals that belong to one ticket; any other error ends the batch.
fn refusal(error: UseCaseError) -> Result<TicketRefusal, UseCaseError> {
    match error {
        UseCaseError::Domain(DomainError::Rule { code, message })
        | UseCaseError::Refused { code, message, .. } => Ok(TicketRefusal { code, message }),
        UseCaseError::Repository(RepositoryError::Conflict(_)) => Ok(TicketRefusal {
            code: "conflict",
            message: "Este ticket foi alterado por outra pessoa. Atualize e tente novamente."
                .to_string(),
        }),
        other => Err(other),
    }
}

/// A ticket the batch stopped at, or never reached: whether it was saved can't be told.
fn interrupted(ticket_id: Uuid) -> TicketChoice {
    TicketChoice {
        ticket_id,
        scale_code: None,
        refusal: Some(TicketRefusal {
            code: "internal",
            message: "Algo deu errado antes de confirmar este ticket. Confira na lista e tente \
                      novamente."
                .to_string(),
        }),
    }
}

impl ChooseWithoutHarvestUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
            active: WITHOUT_HARVEST_ACTIVE,
            approval_active: MANUAL_APPROVAL_ACTIVE,
        }
    }

    /// Each ticket is saved by itself, so one refused never holds the others. An unexpected error
    /// ends the request only while nothing was saved; later, it is answered per ticket.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChooseWithoutHarvestRequest,
    ) -> Result<Vec<TicketChoice>, UseCaseError> {
        actor.require("ticket:update")?;
        if actor.user_id().is_none() {
            return Err(UseCaseError::Forbidden("user"));
        }
        if !self.active {
            return Err(rule(
                "without_harvest_unavailable",
                "Ainda não dá para deixar tickets sem safra.",
            ));
        }
        let mut seen = HashSet::new();
        let ids: Vec<Uuid> = request
            .ticket_ids
            .into_iter()
            .filter(|id| seen.insert(*id))
            .collect();
        if ids.is_empty() || ids.len() > MAX_TICKETS {
            return Err(UseCaseError::Domain(DomainError::Invalid {
                field: "ticket_ids",
                message: format!("Escolha de 1 a {MAX_TICKETS} tickets."),
            }));
        }
        let mut choices = Vec::with_capacity(ids.len());
        let mut remaining = ids.into_iter();
        while let Some(ticket_id) = remaining.next() {
            match self.answer(actor, ticket_id, request.without_harvest).await {
                Ok(choice) => choices.push(choice),
                Err(error) if choices.iter().any(|choice| choice.refusal.is_none()) => {
                    tracing::error!(
                        %ticket_id,
                        error = %root_cause(&error),
                        "leaving tickets without harvest stopped"
                    );
                    choices.push(interrupted(ticket_id));
                    choices.extend(remaining.by_ref().map(interrupted));
                }
                Err(error) => return Err(error),
            }
        }
        Ok(choices)
    }

    async fn answer(
        &self,
        actor: &Actor,
        ticket_id: Uuid,
        without_harvest: bool,
    ) -> Result<TicketChoice, UseCaseError> {
        let Some(ticket) = self
            .ticket_repository
            .find_by_id(actor.company_id(), ticket_id)
            .await?
        else {
            return Ok(TicketChoice {
                ticket_id,
                scale_code: None,
                refusal: Some(TicketRefusal {
                    code: "not_found",
                    message: "Esse ticket não existe mais.".to_string(),
                }),
            });
        };
        let scale_code = Some(ticket.scale_code().to_string());
        let refusal = match self.choose(actor, ticket, without_harvest).await {
            Ok(()) => None,
            Err(error) => Some(refusal(error)?),
        };
        Ok(TicketChoice {
            ticket_id,
            scale_code,
            refusal,
        })
    }

    async fn choose(
        &self,
        actor: &Actor,
        mut ticket: Ticket,
        without_harvest: bool,
    ) -> Result<(), UseCaseError> {
        let chosen_harvest = ticket.stock().harvest_id();
        let before = choice_json(&ticket);
        if !ticket.choose_without_harvest(without_harvest)? {
            return Ok(());
        }
        if without_harvest {
            self.ensure_not_counted(actor.company_id(), &ticket).await?;
        }
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        if let Some(product_id) = aliases.links(&ticket).product_id {
            ensure_harvest_open(
                self.sources.closed_harvests.as_ref(),
                actor.company_id(),
                product_id,
                chosen_harvest,
                ticket.second_weighing_at(),
            )
            .await?;
        }
        ticket.ask_approval_again(true, self.approval_active);
        let action = ActionPerformed::new(
            actor,
            "weighing.ticket.without_harvest",
            "ticket",
            ticket.id(),
        )
        .before(before)
        .after(choice_json(&ticket));
        self.ticket_repository.save(&ticket, &action, &[]).await?;
        Ok(())
    }

    /// A closing takes only exits. One made after this reading is met by `repost_surplus_tickets`.
    async fn ensure_not_counted(
        &self,
        company_id: Uuid,
        ticket: &Ticket,
    ) -> Result<(), UseCaseError> {
        if ticket.direction() != Direction::Outbound {
            return Ok(());
        }
        match self
            .sources
            .closed_harvests
            .counting(company_id, ticket.id())
            .await?
        {
            Some(harvest) => Err(UseCaseError::Refused {
                code: MANUAL_TICKET_HARVEST_CLOSED,
                message: format!(
                    "A {} está fechada e este ticket já entrou na conta do fechamento. Para \
                     deixá-lo sem safra, reabra a safra, marque o ticket e feche de novo. Se a \
                     sobra já foi lançada no estoque, reabrir não a desfaz: acerte a diferença \
                     com um ajuste de estoque.",
                    harvest_text(&harvest.name)
                ),
                reason: None,
                harvest_id: Some(harvest.id),
            }),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use chrono::NaiveDate;
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::ports::closed_harvests::{ClosedHarvests, HarvestRef};
    use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
    use crate::application::repositories::fakes::store::FakeStore;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::ticket::register_manual::{
        RegisterManualTicketRequest, RegisterManualTicketUseCase,
    };
    use crate::enterprise::entities::ticket::TicketLinks;
    use crate::enterprise::value_objects::manual_ticket::ManualApproval;
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    async fn choose(
        world: &World,
        sources: TicketSources,
        actor: &Actor,
        ticket_ids: Vec<Uuid>,
        without_harvest: bool,
    ) -> Result<Vec<TicketChoice>, UseCaseError> {
        ChooseWithoutHarvestUseCase {
            active: true,
            ..ChooseWithoutHarvestUseCase::new(world.store.clone(), sources)
        }
        .handle(
            actor,
            ChooseWithoutHarvestRequest {
                ticket_ids,
                without_harvest,
            },
        )
        .await
    }

    fn codes(choices: &[TicketChoice]) -> Vec<Option<&'static str>> {
        choices
            .iter()
            .map(|choice| choice.refusal.as_ref().map(|refusal| refusal.code))
            .collect()
    }

    #[tokio::test]
    async fn marking_or_unmarking_an_approved_manual_ticket_asks_for_a_new_approval() {
        for without_harvest in [true, false] {
            let world = World::new();
            let ticket = approved_and_undone(&world, !without_harvest).await;

            let choices = choose(
                &world,
                world.sources(),
                &owner(world.company_id),
                vec![ticket.id()],
                without_harvest,
            )
            .await
            .unwrap();

            assert_eq!(codes(&choices), [None]);
            let stored = world.store.ticket(ticket.id()).unwrap();
            assert_eq!(stored.manual().unwrap().approval, ManualApproval::Waiting);
            assert_eq!(stored.stock().status(), StockStatus::Reverted);
            assert_eq!(stored.stock().without_harvest(), without_harvest);
        }
    }

    #[tokio::test]
    async fn choosing_what_the_ticket_already_has_keeps_its_approval() {
        let world = World::new();
        let ticket = approved_and_undone(&world, true).await;

        choose(
            &world,
            world.sources(),
            &owner(world.company_id),
            vec![ticket.id()],
            true,
        )
        .await
        .unwrap();

        assert_eq!(world.store.ticket(ticket.id()), Some(ticket));
    }

    async fn approved_and_undone(world: &World, without_harvest: bool) -> Ticket {
        let ticket = RegisterManualTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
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
                    second_weighing_at: "2026-10-13T09:20:00-03:00".parse().unwrap(),
                    tractor_plate: Some("ABC1D23".to_string()),
                    trailer_plates: Vec::new(),
                    harvest_id: None,
                    reason: Some("paper_ticket".to_string()),
                    reason_text: None,
                    source_document: None,
                    weight_confirmed: false,
                },
            )
            .await
            .unwrap()
            .data;
        world.store.update_ticket(ticket.id(), |ticket| {
            let links = TicketLinks {
                product_id: Some(world.soybean),
                producer: ParticipantLink::Partner(world.magno),
                ..TicketLinks::default()
            };
            ticket.choose_without_harvest(without_harvest).unwrap();
            ticket
                .approve_manual(Uuid::now_v7(), chrono::Utc::now(), &links)
                .unwrap();
            ticket.record_posted(Uuid::now_v7(), None);
            ticket.revert().unwrap();
            ticket.record_reversed();
        });
        world.store.forget_writes();
        world.store.ticket(ticket.id()).unwrap()
    }

    /// A second ticket of the same truck codes, refused by the stock.
    async fn another_refused(world: &World) -> Ticket {
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.scale_code = "48214".to_string();
        let ticket = world.import_request(request).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        world.store.forget_writes();
        ticket
    }

    #[tokio::test]
    async fn while_it_is_off_nothing_is_written() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;

        let answer = ChooseWithoutHarvestUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                ChooseWithoutHarvestRequest {
                    ticket_ids: vec![ticket.id()],
                    without_harvest: true,
                },
            )
            .await;

        assert!(matches!(
            answer,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "without_harvest_unavailable",
                ..
            }))
        ));
        assert!(world.store.actions().is_empty());
        assert_eq!(world.store.ticket(ticket.id()), Some(ticket));
    }

    #[tokio::test]
    async fn several_tickets_get_one_result_each_and_a_refused_one_does_not_hold_the_others() {
        let world = World::new().linked();
        let posted = world.ticket_in(StockStatus::Posted).await;
        let refused = another_refused(&world).await;
        let missing = Uuid::now_v7();

        let choices = choose(
            &world,
            world.sources(),
            &member(world.company_id, &["ticket:update"]),
            vec![posted.id(), missing, refused.id(), refused.id()],
            true,
        )
        .await
        .unwrap();

        assert_eq!(
            codes(&choices),
            [Some("ticket_in_stock"), Some("not_found"), None]
        );
        assert_eq!(choices[0].scale_code.as_deref(), Some("48213"));
        assert_eq!(choices[1].scale_code, None);
        assert_eq!(choices[2].scale_code.as_deref(), Some("48214"));
        let stored = world.store.ticket(refused.id()).unwrap();
        assert!(stored.stock().without_harvest());
        assert_eq!(stored.stock().status(), StockStatus::Rejected);
        assert!(
            !world
                .store
                .ticket(posted.id())
                .unwrap()
                .stock()
                .without_harvest()
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.ticket.without_harvest");
        assert_eq!(
            actions[0].before.as_ref().unwrap()["without_harvest"],
            false
        );
        assert_eq!(actions[0].after.as_ref().unwrap()["without_harvest"], true);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn an_unexpected_error_after_a_save_is_answered_per_ticket_and_stops_the_batch() {
        let world = World::new().linked();
        let saved = world.ticket_in(StockStatus::Rejected).await;
        let failing = another_refused(&world).await;
        world.store.fail_saves_of(failing.id());
        let untried = Uuid::now_v7();

        let choices = choose(
            &world,
            world.sources(),
            &owner(world.company_id),
            vec![saved.id(), failing.id(), untried],
            true,
        )
        .await
        .unwrap();

        assert_eq!(codes(&choices), [None, Some("internal"), Some("internal")]);
        assert_eq!(choices[1].ticket_id, failing.id());
        assert_eq!(choices[2].ticket_id, untried);
        let stored = |id| world.store.ticket(id).unwrap();
        assert!(stored(saved.id()).stock().without_harvest());
        assert!(!stored(failing.id()).stock().without_harvest());
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_unexpected_error_before_any_save_ends_the_request() {
        let world = World::new().linked();
        let failing = world.ticket_in(StockStatus::Rejected).await;
        world.store.fail_saves_of(failing.id());

        let answer = choose(
            &world,
            world.sources(),
            &owner(world.company_id),
            vec![Uuid::now_v7(), failing.id()],
            true,
        )
        .await;

        assert!(matches!(answer, Err(UseCaseError::Repository(_))));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_choice_is_undone_and_asking_twice_writes_once() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        let actor = owner(world.company_id);

        for without_harvest in [true, true, false, false] {
            let choices = choose(
                &world,
                world.sources(),
                &actor,
                vec![ticket.id()],
                without_harvest,
            )
            .await
            .unwrap();
            assert_eq!(codes(&choices), [None]);
            assert_eq!(
                world
                    .store
                    .ticket(ticket.id())
                    .unwrap()
                    .stock()
                    .without_harvest(),
                without_harvest
            );
        }

        assert_eq!(world.store.actions().len(), 2);
    }

    #[tokio::test]
    async fn a_closed_harvest_refuses_only_its_own_tickets() {
        let world = World::new().linked();
        let inside = world.ticket_in(StockStatus::Rejected).await;
        let outside = another_refused(&world).await;
        world.store.update_ticket(outside.id(), |ticket| {
            let links = crate::enterprise::entities::ticket::TicketLinks::default();
            ticket.repost(Some(world.harvest), &links).unwrap();
        });
        let day = NaiveDate::from_ymd_opt(2026, 10, 13).unwrap();
        let closed = FakeClosedHarvests::default().with(
            world.company_id,
            world.soybean,
            (day, day),
            HarvestRef {
                id: Uuid::now_v7(),
                name: "Soja 2024/25".to_string(),
            },
        );
        let sources = TicketSources {
            closed_harvests: Arc::new(closed),
            ..world.sources()
        };

        let choices = choose(
            &world,
            sources,
            &owner(world.company_id),
            vec![inside.id(), outside.id()],
            true,
        )
        .await
        .unwrap();

        assert_eq!(
            codes(&choices),
            [Some("manual_ticket_harvest_closed"), None]
        );
        let message = &choices[0].refusal.as_ref().unwrap().message;
        assert!(message.contains("Soja 2024/25"), "{message}");
        assert!(
            !world
                .store
                .ticket(inside.id())
                .unwrap()
                .stock()
                .without_harvest()
        );
    }

    #[tokio::test]
    async fn an_exit_a_closing_in_force_counted_is_refused_and_the_others_go_on() {
        let world = World::new().linked();
        let mut request = world.request();
        request.external_id = "9003".to_string();
        request.direction = "outbound".to_string();
        let counted = world.import_request(request).await;
        world.store.update_ticket(counted.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        let other = another_refused(&world).await;
        let closed = FakeClosedHarvests::default().counted(
            world.company_id,
            counted.id(),
            HarvestRef {
                id: Uuid::now_v7(),
                name: "Milho 2024/25".to_string(),
            },
        );
        let sources = TicketSources {
            closed_harvests: Arc::new(closed),
            ..world.sources()
        };

        let choices = choose(
            &world,
            sources,
            &owner(world.company_id),
            vec![counted.id(), other.id()],
            true,
        )
        .await
        .unwrap();

        assert_eq!(
            codes(&choices),
            [Some("manual_ticket_harvest_closed"), None]
        );
        let message = &choices[0].refusal.as_ref().unwrap().message;
        assert!(
            message.starts_with("A safra Milho 2024/25 está fechada"),
            "{message}"
        );
        assert!(message.contains("reabra a safra"), "{message}");
        let stored = |id| world.store.ticket(id).unwrap();
        assert!(!stored(counted.id()).stock().without_harvest());
        assert!(stored(other.id()).stock().without_harvest());
    }

    /// Another person changes the ticket between its reading and its saving.
    struct ChangedMeanwhile {
        store: Arc<FakeStore>,
        ticket_id: Uuid,
    }

    #[async_trait]
    impl ClosedHarvests for ChangedMeanwhile {
        async fn closed(
            &self,
            _company_id: Uuid,
            _product_id: Uuid,
            _harvest_id: Option<Uuid>,
            _on: NaiveDate,
        ) -> Result<Option<HarvestRef>, UseCaseError> {
            self.store.update_ticket(self.ticket_id, |ticket| {
                *ticket = ticket.with_next_version();
            });
            Ok(None)
        }

        async fn counting(
            &self,
            _company_id: Uuid,
            _ticket_id: Uuid,
        ) -> Result<Option<HarvestRef>, UseCaseError> {
            Ok(None)
        }
    }

    #[tokio::test]
    async fn a_ticket_changed_by_two_people_at_once_answers_a_conflict_of_its_own() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let sources = TicketSources {
            closed_harvests: Arc::new(ChangedMeanwhile {
                store: world.store.clone(),
                ticket_id: ticket.id(),
            }),
            ..world.sources()
        };

        let choices = choose(
            &world,
            sources,
            &owner(world.company_id),
            vec![ticket.id()],
            true,
        )
        .await
        .unwrap();

        assert_eq!(codes(&choices), [Some("conflict")]);
        let stored = world.store.ticket(ticket.id()).unwrap();
        assert!(!stored.stock().without_harvest());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_the_permission_a_person_the_same_company_and_1_to_100_tickets() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let ids = vec![ticket.id()];
        for actor in [
            member(world.company_id, &["ticket:read"]),
            integration(world.company_id, &["ticket:update"]),
        ] {
            assert!(matches!(
                choose(&world, world.sources(), &actor, ids.clone(), true).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        let stranger = choose(
            &world,
            world.sources(),
            &owner(Uuid::now_v7()),
            ids.clone(),
            true,
        )
        .await
        .unwrap();
        assert_eq!(codes(&stranger), [Some("not_found")]);
        let many = (0..=MAX_TICKETS).map(|_| Uuid::now_v7()).collect();
        for ids in [Vec::new(), many] {
            assert!(matches!(
                choose(&world, world.sources(), &owner(world.company_id), ids, true).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "ticket_ids",
                    ..
                }))
            ));
        }
    }
}
