use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::register_manual::MANUAL_APPROVAL_ACTIVE;
use super::{
    TicketAliasMap, TicketLabels, TicketSources, ensure_harvest_open, ensure_note_without_supplies,
    ensure_old_one_reviewed, possible_duplicate_message, rule, stock_json, stock_requested,
};
use crate::application::repositories::traits::ticket_repository::{
    Admission, PossibleDuplicate, TicketRepository,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::reason::Reason;

pub struct RepostTicketRequest {
    pub id: Uuid,
    pub harvest_id: Option<Option<Uuid>>,
    /// The person saw the possible duplicate and posts it anyway (#150).
    pub post_anyway: bool,
    /// Mandatory for an exit sent to a harvest the ticket doesn't have yet (#99, AC-6).
    pub reason: Option<String>,
}

pub struct RepostTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct RepostTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    approval_active: bool,
}

impl RepostTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
            approval_active: MANUAL_APPROVAL_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RepostTicketRequest,
    ) -> Result<RepostTicketResponse, UseCaseError> {
        actor.require("ticket:update")?;
        if request.post_anyway && actor.user_id().is_none() {
            return Err(UseCaseError::Forbidden("user"));
        }

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        ticket.ensure_repostable()?;
        ensure_old_one_reviewed(self.ticket_repository.as_ref(), &ticket).await?;
        let another_harvest = request.harvest_id.flatten().is_some_and(|harvest_id| {
            ticket.direction() == Direction::Outbound
                && ticket.stock().harvest_id() != Some(harvest_id)
        });
        let reason = request
            .reason
            .filter(|reason| !reason.trim().is_empty())
            .or_else(|| another_harvest.then(String::new))
            .map(|reason| Reason::of_harvest_change(&reason))
            .transpose()?;
        let before = stock_json(&ticket);
        let approved = (
            ticket.stock().harvest_id(),
            ticket.stock().without_harvest(),
        );
        if request.harvest_id.is_some() {
            ticket.forget_without_harvest();
        }
        let harvest_id = match request.harvest_id {
            None => ticket.stock().harvest_id(),
            Some(None) => None,
            Some(Some(harvest_id)) => {
                if !self
                    .sources
                    .harvests
                    .exists(actor.company_id(), harvest_id)
                    .await?
                {
                    return Err(UseCaseError::NotFound("harvest"));
                }
                Some(harvest_id)
            }
        };

        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        if ticket.manual().is_some()
            && let Some(product_id) = aliases.links(&ticket).product_id
        {
            ensure_harvest_open(
                self.sources.closed_harvests.as_ref(),
                actor.company_id(),
                product_id,
                harvest_id,
                ticket.second_weighing_at(),
            )
            .await?;
        }
        let compared = self.compared(&ticket).await?;
        if !compared.is_empty() {
            if !request.post_anyway {
                return Err(rule(
                    "possible_duplicate",
                    &possible_duplicate_message(&compared),
                ));
            }
            ticket.post_anyway();
        }
        ticket.end_approval(
            (harvest_id, ticket.stock().without_harvest()) != approved,
            self.approval_active,
        );
        let Admission {
            ticket,
            mut action,
            events,
            ..
        } = reposted(actor, ticket, harvest_id, &aliases)?;
        if !events.is_empty() {
            ensure_note_without_supplies(self.ticket_repository.as_ref(), actor, &ticket).await?;
        }
        action.before = Some(before);
        if !compared.is_empty()
            && let Some(after) = action.after.as_mut()
        {
            after["possible_duplicates"] = compared
                .iter()
                .map(|other| json!({ "ticket_id": other.other_id, "scale_code": other.other_code }))
                .collect();
        }
        if let Some(reason) = reason
            && let Some(after) = action.after.as_mut()
        {
            after["reason"] = json!(reason.as_str());
            action.personal_fields = vec!["/reason".to_string()];
            action.subject_ids = aliases.partner_ids(&ticket);
        }
        let ticket = self
            .ticket_repository
            .save(&ticket, &action, &events)
            .await?
            .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(RepostTicketResponse {
            data: ticket,
            labels,
        })
    }

    async fn compared(&self, ticket: &Ticket) -> Result<Vec<PossibleDuplicate>, UseCaseError> {
        Ok(self
            .ticket_repository
            .possible_duplicates(ticket.company_id(), &[ticket.id()])
            .await?)
    }
}

pub fn reposted(
    actor: &Actor,
    mut ticket: Ticket,
    harvest_id: Option<Uuid>,
    aliases: &TicketAliasMap,
) -> Result<Admission, UseCaseError> {
    let before = stock_json(&ticket);
    let events: Vec<_> = ticket
        .repost(harvest_id, &aliases.links(&ticket))?
        .map(|request| stock_requested(actor, &ticket, request))
        .into_iter()
        .collect();
    let action = ActionPerformed::new(actor, "weighing.ticket.repost", "ticket", ticket.id())
        .before(before)
        .after(stock_json(&ticket));
    Ok(Admission {
        ticket,
        action,
        events,
        scale_event: None,
        alert: None,
    })
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::events::TicketStockRequested;

    use super::*;
    use shared_kernel::events::TicketStockReversalRequested;

    use crate::application::usecases::fixtures::{
        World, decimal, integration, member, nothing_linked, owner,
    };
    use crate::application::usecases::ticket::revert::{RevertTicketRequest, RevertTicketUseCase};
    use crate::application::usecases::ticket::update::{
        DiscountChoice, UpdateTicketRequest, UpdateTicketUseCase,
    };

    use crate::application::usecases::ticket::register_manual::{
        RegisterManualTicketRequest, RegisterManualTicketUseCase,
    };
    use crate::enterprise::entities::ticket::TicketLinks;
    use crate::enterprise::value_objects::manual_ticket::ManualApproval;
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
    use crate::enterprise::value_objects::stock_status::StockStatus;
    use shared_kernel::value_objects::PartnerType;

    /// A manual ticket whose posting was undone: one approved before, or typed before the rule.
    async fn undone_manual(world: &World, approved: bool) -> Ticket {
        let register = RegisterManualTicketUseCase::new(world.store.clone(), world.sources());
        let register = if approved {
            register
        } else {
            register.before_the_approval()
        };
        let ticket = register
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
            if approved {
                let links = TicketLinks {
                    product_id: Some(world.soybean),
                    producer: ParticipantLink::Partner(world.magno),
                    ..TicketLinks::default()
                };
                ticket
                    .approve_manual(Uuid::now_v7(), chrono::Utc::now(), &links)
                    .unwrap();
            }
            ticket.record_posted(Uuid::now_v7(), None);
            ticket.revert().unwrap();
            ticket.record_reversed();
        });
        world.store.forget_writes();
        world.store.ticket(ticket.id()).unwrap()
    }

    async fn relaunched(
        world: &World,
        ticket: &Ticket,
        harvest_id: Option<Option<Uuid>>,
        approval_active: bool,
    ) -> Ticket {
        RepostTicketUseCase {
            approval_active,
            ..usecase(world)
        }
        .handle(
            &clerk(world),
            RepostTicketRequest {
                id: ticket.id(),
                harvest_id,
                post_anyway: false,
                reason: None,
            },
        )
        .await
        .unwrap()
        .data
    }

    #[tokio::test]
    async fn an_approved_ticket_relaunched_with_another_harvest_waits_for_a_new_approval() {
        let world = World::new();
        let ticket = undone_manual(&world, true).await;

        let waiting = relaunched(&world, &ticket, Some(Some(world.harvest)), false).await;

        assert!(waiting.waits_for_approval());
        assert_eq!(waiting.stock().harvest_id(), Some(world.harvest));
        assert_eq!(waiting.manual().unwrap().approval, ManualApproval::Waiting);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_relaunch_that_changes_nothing_asks_for_no_approval() {
        for approved in [true, false] {
            for same in [None, Some(None)] {
                let world = World::new();
                let ticket = undone_manual(&world, approved).await;

                let sent = relaunched(&world, &ticket, same, true).await;

                assert_eq!(sent.stock().status(), StockStatus::Requested);
                assert_eq!(world.store.published::<TicketStockRequested>().len(), 1);
            }
        }
    }

    #[tokio::test]
    async fn a_ticket_from_before_the_rule_relaunched_with_another_harvest_waits_once_it_is_on() {
        for (approval_active, waits) in [(true, true), (false, false)] {
            let world = World::new();
            let ticket = undone_manual(&world, false).await;
            let harvest = Some(Some(world.harvest));

            let sent = relaunched(&world, &ticket, harvest, approval_active).await;

            assert_eq!(sent.waits_for_approval(), waits);
            assert_eq!(world.store.events().is_empty(), waits);
        }
    }

    fn usecase(world: &World) -> RepostTicketUseCase {
        RepostTicketUseCase::new(world.store.clone(), world.sources())
    }

    fn clerk(world: &World) -> Actor {
        member(world.company_id, &["ticket:update"])
    }

    #[tokio::test]
    async fn a_rejected_ticket_goes_back_to_the_stock_with_the_chosen_harvest() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;

        let reposted = usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: Some(Some(world.harvest)),
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(reposted.data.stock().status(), StockStatus::Requested);
        assert_eq!(reposted.data.stock().rejection(), None);
        assert_eq!(
            reposted.labels.harvest_name(world.harvest),
            Some("Soja 2025/26")
        );
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].harvest_id, Some(world.harvest));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.repost");
        assert_eq!(action.before.as_ref().unwrap()["stock_status"], "rejected");
        assert_eq!(action.after.as_ref().unwrap()["stock_status"], "requested");
    }

    fn refuse(world: &World, id: Uuid) {
        world.store.update_ticket(id, |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        world.store.forget_writes();
    }

    async fn refused_exit(world: &World) -> Ticket {
        let mut request = world.request();
        request.direction = "outbound".to_string();
        let ticket = world.import_request(request).await;
        refuse(world, ticket.id());
        ticket
    }

    fn sent_to(harvest_id: Uuid, ticket: &Ticket, reason: Option<&str>) -> RepostTicketRequest {
        RepostTicketRequest {
            id: ticket.id(),
            harvest_id: Some(Some(harvest_id)),
            post_anyway: false,
            reason: reason.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn an_exit_goes_to_another_harvest_only_with_a_reason_kept_in_the_history() {
        let world = World::new().linked();
        let ticket = refused_exit(&world).await;
        let key = integration(world.company_id, &["ticket:update"]);

        for actor in [clerk(&world), key] {
            for reason in [None, Some(" "), Some("ok")] {
                assert!(matches!(
                    usecase(&world)
                        .handle(&actor, sent_to(world.harvest, &ticket, reason))
                        .await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "reason",
                        ..
                    }))
                ));
            }
        }
        assert!(world.store.actions().is_empty());
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Rejected
        );

        let reason = Some(" Preferência do produtor ");
        usecase(&world)
            .handle(&clerk(&world), sent_to(world.harvest, &ticket, reason))
            .await
            .unwrap();

        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested[0].harvest_id, Some(world.harvest));
        let action = &world.store.actions()[0];
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["harvest_id"], json!(world.harvest));
        assert_eq!(after["reason"], "Preferência do produtor");
        assert_eq!(action.personal_fields, ["/reason"]);
        assert_eq!(action.subject_ids, [world.magno]);
    }

    #[tokio::test]
    async fn an_exit_that_keeps_its_harvest_or_leaves_it_to_the_stock_needs_no_reason() {
        let world = World::new().linked();
        let ticket = refused_exit(&world).await;
        let reason = Some("Preferência do produtor");
        usecase(&world)
            .handle(&clerk(&world), sent_to(world.harvest, &ticket, reason))
            .await
            .unwrap();

        for (named, harvest_id) in [
            (None, Some(world.harvest)),
            (Some(Some(world.harvest)), Some(world.harvest)),
            (Some(None), None),
        ] {
            refuse(&world, ticket.id());

            let sent = relaunched(&world, &ticket, named, true).await;

            assert_eq!(sent.stock().status(), StockStatus::Requested);
            assert_eq!(sent.stock().harvest_id(), harvest_id);
            let action = &world.store.actions()[0];
            assert_eq!(action.after.as_ref().unwrap().get("reason"), None);
            assert!(action.personal_fields.is_empty());
        }
    }

    #[tokio::test]
    async fn an_empty_reason_counts_as_absent_where_none_is_needed() {
        let world = World::new().linked();
        let entry = world.ticket_in(StockStatus::Rejected).await;

        for reason in ["", " "] {
            usecase(&world)
                .handle(&clerk(&world), sent_to(world.harvest, &entry, Some(reason)))
                .await
                .unwrap();

            let action = &world.store.actions()[0];
            assert_eq!(action.after.as_ref().unwrap().get("reason"), None);
            assert!(action.personal_fields.is_empty());
            refuse(&world, entry.id());
        }
    }

    #[tokio::test]
    async fn a_reverted_and_corrected_ticket_is_reposted_with_the_new_final_weight() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &clerk(&world),
                UpdateTicketRequest {
                    gross_weight_kg: Some(34_000),
                    ..UpdateTicketRequest::new(ticket.id(), "Peso digitado errado")
                },
            )
            .await
            .unwrap();

        usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap();

        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].quantity_grams, 18_460_000);
    }

    #[tokio::test]
    async fn a_reverted_ticket_with_corrected_discounts_is_reposted_at_its_new_final_weight() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &clerk(&world),
                UpdateTicketRequest {
                    discounts: Some(vec![DiscountChoice {
                        alias_id: ticket.discounts()[0].alias_id(),
                        measured_value: None,
                        discount_percentage: Some(decimal("2.125")),
                        weight_kg: decimal("382.5"),
                    }]),
                    ..UpdateTicketRequest::new(ticket.id(), "Desconto digitado errado")
                },
            )
            .await
            .unwrap();

        let reposted = usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap();

        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].quantity_grams, 17_617_500);
        assert_eq!(reposted.data.stock().weight_grams(), Some(17_617_500));
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.after.unwrap()["stock_weight_kg"], "17617.5");
    }

    #[tokio::test]
    async fn a_ticket_posted_before_at_its_net_weight_is_reverted_by_its_movement_and_reposted_at_its_final_weight()
     {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        world
            .store
            .update_ticket(ticket.id(), Ticket::sent_before_the_final_weight);
        let movement_id = ticket.stock().movement_id().unwrap();
        world.store.forget_writes();

        RevertTicketUseCase::new(world.store.clone(), world.sources(), nothing_linked())
            .handle(
                &clerk(&world),
                RevertTicketRequest {
                    id: ticket.id(),
                    reason: "Peso errado".to_string(),
                },
            )
            .await
            .unwrap();
        let reversal = world.store.published::<TicketStockReversalRequested>();
        world.store.update_ticket(ticket.id(), |ticket| {
            assert!(ticket.record_reversed());
        });
        assert_eq!(
            world
                .store
                .ticket(ticket.id())
                .unwrap()
                .stock()
                .weight_grams(),
            None
        );
        let reposted = usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(reversal.len(), 1);
        assert_eq!(reversal[0].movement_id, movement_id);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].quantity_grams, 17_460_000);
        assert_eq!(reposted.data.stock().weight_grams(), Some(17_460_000));
    }

    #[tokio::test]
    async fn an_absent_harvest_keeps_the_ticket_choice_and_null_clears_it() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: Some(Some(world.harvest)),
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap();
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });

        let kept = usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap()
            .data;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("harvest_not_found");
        });
        let cleared = usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: Some(None),
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(kept.stock().harvest_id(), Some(world.harvest));
        assert_eq!(cleared.stock().harvest_id(), None);
    }

    #[tokio::test]
    async fn an_absent_harvest_keeps_sem_safra_and_null_gives_the_choice_back_to_the_stock() {
        for (harvest_id, kept) in [(None, true), (Some(None), false)] {
            let world = World::new().linked();
            let ticket = world.ticket_in(StockStatus::Rejected).await;
            world.store.update_ticket(ticket.id(), |ticket| {
                ticket.choose_without_harvest(true).unwrap();
            });

            let reposted = usecase(&world)
                .handle(
                    &clerk(&world),
                    RepostTicketRequest {
                        id: ticket.id(),
                        harvest_id,
                        post_anyway: false,
                        reason: None,
                    },
                )
                .await
                .unwrap()
                .data;

            assert_eq!(reposted.stock().without_harvest(), kept);
            let requested = world.store.published::<TicketStockRequested>();
            assert_eq!(requested.len(), 1);
            assert_eq!(requested[0].without_harvest, kept);
            assert_eq!(requested[0].harvest_id, None);
            assert_eq!(reposted.stock().harvest_id(), None);
            let action = world.store.actions().pop().unwrap();
            assert_eq!(action.before.unwrap()["without_harvest"], true);
            assert_eq!(action.after.unwrap()["without_harvest"], kept);
        }
    }

    #[tokio::test]
    async fn without_links_a_reposted_ticket_waits_for_them() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(None).unwrap()
            });

        let reposted = usecase(&world)
            .handle(
                &clerk(&world),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reposted.stock().status(), StockStatus::AwaitingLinks);
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn only_a_rejected_or_reverted_ticket_is_reposted() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &clerk(&world),
                    RepostTicketRequest {
                        id: ticket.id(),
                        harvest_id: None,
                        post_anyway: false,
                        reason: None,
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_not_repostable",
                ..
            }))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_harvest_of_another_company_is_not_found() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &clerk(&world),
                    RepostTicketRequest {
                        id: ticket.id(),
                        harvest_id: Some(Some(Uuid::now_v7())),
                        post_anyway: false,
                        reason: None,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Rejected
        );
    }

    #[tokio::test]
    async fn requires_ticket_update_in_the_active_company() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let request = || RepostTicketRequest {
            id: ticket.id(),
            harvest_id: None,
            post_anyway: false,
            reason: None,
        };

        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &["ticket:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("ticket:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request())
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }

    #[tokio::test]
    async fn a_ticket_deleted_at_the_scale_never_goes_back_to_the_stock_while_held() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        world.detect_removal(ticket.id());

        assert!(matches!(
            usecase(&world)
                .handle(
                    &clerk(&world),
                    RepostTicketRequest {
                        id: ticket.id(),
                        harvest_id: None,
                        post_anyway: false,
                        reason: None,
                    },
                )
                .await,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "ticket_removed_at_scale",
                ..
            }))
        ));
        assert!(world.store.events().is_empty());
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Rejected
        );
    }
}
