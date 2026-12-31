use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry, ScaleReviewKind};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    AliasReaders, SCALE_REMOVAL_PERSONAL_FIELDS, TicketAliasMap, apply_scale_change, review_notice,
    scale_change_action, scale_removal_json, stock_json,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    Recorded, RemovalAnswer, StockAnswer, TicketRepository,
};
use crate::application::usecases::require_system;
use crate::enterprise::entities::ticket::RemovalChange;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::negative_balance::NegativeBalance;
use crate::enterprise::value_objects::residue::ResidueAnswer;
use crate::enterprise::value_objects::scale_review::ScaleChangeStatus;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StockResult {
    Posted {
        movement_id: Uuid,
        negative_balance: Option<NegativeBalance>,
    },
    PostedIn {
        movement_id: Uuid,
        negative_balance: Option<NegativeBalance>,
        harvest: Option<Option<Uuid>>,
        residue: Option<ResidueAnswer>,
    },
    Rejected {
        code: String,
    },
    Reversed,
    ReversalRejected {
        code: String,
        title_id: Option<Uuid>,
    },
}

pub struct ApplyStockResultRequest {
    pub ticket_id: Uuid,
    pub result: StockResult,
    pub inbox: InboxEntry,
}

pub struct ApplyStockResultResponse {
    pub data: Option<Ticket>,
    /// The entry of residue the ticket had when the answer came.
    pub residue_movement_id: Option<Uuid>,
}

pub struct ApplyStockResultUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    aliases: AliasReaders,
    scales: Arc<dyn ScaleRepository>,
}

impl ApplyStockResultUseCase {
    pub fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        aliases: AliasReaders,
        scales: Arc<dyn ScaleRepository>,
    ) -> Self {
        Self {
            ticket_repository,
            aliases,
            scales,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ApplyStockResultRequest,
    ) -> Result<ApplyStockResultResponse, UseCaseError> {
        require_system(actor)?;

        let Some(mut ticket) = self
            .ticket_repository
            .find_any(actor.company_id(), request.ticket_id)
            .await?
        else {
            self.ticket_repository.answer(&request.inbox, None).await?;
            return Ok(ApplyStockResultResponse {
                data: None,
                residue_movement_id: None,
            });
        };
        let before = stock_json(&ticket);
        let residue_movement_id = ticket.stock().residue_movement_id();
        let changed = match &request.result {
            StockResult::Posted {
                movement_id,
                negative_balance,
            } => ticket.record_posted(*movement_id, *negative_balance),
            StockResult::PostedIn {
                movement_id,
                negative_balance,
                harvest,
                residue,
            } => {
                let posted = ticket.record_posted_in(*movement_id, *negative_balance, *harvest);
                if posted {
                    ticket.record_residue(*residue);
                }
                posted
            }
            StockResult::Rejected { code } => ticket.record_rejected(code),
            StockResult::Reversed => ticket.record_reversed(),
            StockResult::ReversalRejected { code, title_id } => {
                ticket.record_reversal_rejected(code, *title_id)
            }
        };
        if !changed {
            self.ticket_repository.answer(&request.inbox, None).await?;
            return Ok(ApplyStockResultResponse {
                data: None,
                residue_movement_id,
            });
        }

        let action = ActionPerformed::new(
            actor,
            "weighing.ticket.apply_stock_result",
            "ticket",
            ticket.id(),
        )
        .before(before)
        .after(stock_json(&ticket));
        let now = Utc::now();
        let mut removal = match &request.result {
            StockResult::Reversed => ticket
                .settle_scale_removal_reversal(None, now)
                .map(|change| (change, "weighing.ticket.scale_removal_excluded")),
            StockResult::ReversalRejected { code, .. } => ticket
                .settle_scale_removal_reversal(Some(code), now)
                .map(|change| (change, "weighing.ticket.scale_removal_to_review")),
            StockResult::Posted { .. }
            | StockResult::PostedIn { .. }
            | StockResult::Rejected { .. } => None,
        };
        let reversal_answer = matches!(
            request.result,
            StockResult::Reversed | StockResult::ReversalRejected { .. }
        );
        let aliases = if removal.is_some() || reversal_answer {
            TicketAliasMap::load(&self.aliases, actor.company_id(), &[&ticket]).await?
        } else {
            TicketAliasMap::default()
        };
        let mut extra: Vec<Recorded> = Vec::new();
        if removal.is_none() {
            let before = ticket.pending_scale_change().cloned();
            let settled = match &request.result {
                StockResult::Reversed => ticket.finish_scale_change_reversal(now),
                StockResult::ReversalRejected { code, .. } => {
                    ticket.refuse_scale_change_reversal(code, now)
                }
                _ => None,
            };
            if let Some(change) = settled {
                let name = match change.status() {
                    ScaleChangeStatus::Applied => "weighing.ticket.scale_change_applied",
                    ScaleChangeStatus::InReview => "weighing.ticket.scale_change_to_review",
                    _ => "weighing.ticket.scale_change_superseded",
                };
                if change.status() == ScaleChangeStatus::Applied {
                    extra.push(apply_scale_change(actor, &mut ticket, &change, &aliases)?);
                } else {
                    let mut recorded = Recorded::action(scale_change_action(
                        actor,
                        name,
                        &ticket,
                        before.as_ref(),
                        &change,
                        &aliases,
                    ));
                    if ticket.notify_scale_change_review(now)
                        && let Some(scale) = self
                            .scales
                            .find_any(actor.company_id(), ticket.scale_id())
                            .await?
                    {
                        recorded.events.push(review_notice(
                            actor,
                            &scale,
                            &ticket,
                            ScaleReviewKind::Change,
                        ));
                    }
                    extra.push(recorded);
                }
            }
        }
        if removal.is_none() && extra.is_empty() && request.result == StockResult::Reversed {
            removal = ticket
                .review_after_return(now)
                .map(|change| (change, "weighing.ticket.scale_removal_to_review"));
        }
        let mut removal_events: Vec<EventEnvelope> = Vec::new();
        if let Some((change, _)) = removal.as_mut()
            && ticket.notify_scale_review(now)
        {
            if let Some(notified) = ticket.pending_scale_removal() {
                change.after = notified.clone();
            }
            if let Some(scale) = self
                .scales
                .find_any(actor.company_id(), ticket.scale_id())
                .await?
            {
                removal_events.push(review_notice(
                    actor,
                    &scale,
                    &ticket,
                    ScaleReviewKind::Removal,
                ));
            }
        }
        let removal_action = removal
            .as_ref()
            .map(|(change, name)| removal_record(actor, name, &ticket, change, &aliases));
        let applied = self
            .ticket_repository
            .answer(
                &request.inbox,
                Some(StockAnswer {
                    ticket: &ticket,
                    action: &action,
                    extra: &extra,
                    scale_removal: removal.as_ref().zip(removal_action.as_ref()).map(
                        |((change, _), action)| RemovalAnswer {
                            removal: &change.after,
                            was_returned: change.before.is_returned(),
                            action,
                            events: &removal_events,
                        },
                    ),
                }),
            )
            .await?;

        Ok(ApplyStockResultResponse {
            data: applied.then_some(ticket),
            residue_movement_id,
        })
    }
}

fn removal_record(
    actor: &Actor,
    name: &str,
    ticket: &Ticket,
    change: &RemovalChange,
    aliases: &TicketAliasMap,
) -> ActionPerformed {
    ActionPerformed::new(actor, name, "ticket", ticket.id())
        .before(scale_removal_json(&change.before))
        .after(scale_removal_json(&change.after))
        .personal_fields(SCALE_REMOVAL_PERSONAL_FIELDS)
        .subject_ids(aliases.partner_ids(ticket))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::usecases::fixtures::{World, inbox, owner, system};
    use crate::enterprise::value_objects::residue::TicketResidue;
    use crate::enterprise::value_objects::scale_review::{
        RemovalEventKind, ReviewReason, ScaleRemovalStatus,
    };
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> ApplyStockResultUseCase {
        ApplyStockResultUseCase::new(world.store.clone(), world.aliases(), world.store.clone())
    }

    async fn apply(world: &World, ticket: &Ticket, result: StockResult) -> Option<Ticket> {
        usecase(world)
            .handle(
                &system(world.company_id),
                ApplyStockResultRequest {
                    ticket_id: ticket.id(),
                    result,
                    inbox: inbox("weighing.TicketStockPosted"),
                },
            )
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn a_posted_answer_keeps_the_movement_of_a_requested_ticket() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;
        let movement_id = Uuid::now_v7();

        let posted = apply(
            &world,
            &ticket,
            StockResult::Posted {
                movement_id,
                negative_balance: None,
            },
        )
        .await
        .unwrap();

        assert_eq!(posted.stock().status(), StockStatus::Posted);
        assert_eq!(
            world
                .store
                .ticket(ticket.id())
                .unwrap()
                .stock()
                .movement_id(),
            Some(movement_id)
        );
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.apply_stock_result");
        assert_eq!(action.after.as_ref().unwrap()["stock_status"], "posted");
    }

    #[tokio::test]
    async fn a_posting_that_left_the_producer_negative_keeps_the_fact_until_the_ticket_leaves_the_stock()
     {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;
        let balance = NegativeBalance::new(Some(world.harvest), -2_540_500).unwrap();

        let posted = apply(
            &world,
            &ticket,
            StockResult::Posted {
                movement_id: Uuid::now_v7(),
                negative_balance: Some(balance),
            },
        )
        .await
        .unwrap();

        assert_eq!(posted.stock().status(), StockStatus::Posted);
        assert_eq!(posted.stock().negative_balance(), Some(balance));
        let after = world.store.actions()[0].after.clone().unwrap();
        assert_eq!(after["negative_balance"], true);
        assert_eq!(after["negative_balance_harvest_id"], json!(world.harvest));

        // A refused revert (undoing the exit) brings it back to Posted with the fact.
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.revert().unwrap();
        });
        let reverting = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(reverting.stock().negative_balance(), Some(balance));
        let refused = apply(
            &world,
            &reverting,
            StockResult::ReversalRejected {
                code: "insufficient_stock".to_string(),
                title_id: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(refused.stock().status(), StockStatus::Posted);
        assert_eq!(refused.stock().negative_balance(), Some(balance));

        // Reverted, the ticket no longer counts in the stock: the fact goes.
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.revert().unwrap();
        });
        let reverting = world.store.ticket(ticket.id()).unwrap();
        let reverted = apply(&world, &reverting, StockResult::Reversed)
            .await
            .unwrap();
        assert_eq!(reverted.stock().status(), StockStatus::Reverted);
        assert_eq!(reverted.stock().negative_balance(), None);
    }

    #[tokio::test]
    async fn a_posting_without_the_fact_stores_none() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;

        let posted = apply(
            &world,
            &ticket,
            StockResult::Posted {
                movement_id: Uuid::now_v7(),
                negative_balance: None,
            },
        )
        .await
        .unwrap();

        assert_eq!(posted.stock().negative_balance(), None);
        assert_eq!(
            world.store.actions()[0].after.as_ref().unwrap()["negative_balance"],
            false
        );
    }

    #[tokio::test]
    async fn a_request_waiting_since_before_the_final_weight_is_posted_without_a_stock_weight() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;
        world
            .store
            .update_ticket(ticket.id(), Ticket::sent_before_the_final_weight);
        let waiting = world.store.ticket(ticket.id()).unwrap();

        let posted = apply(
            &world,
            &waiting,
            StockResult::Posted {
                movement_id: Uuid::now_v7(),
                negative_balance: None,
            },
        )
        .await
        .unwrap();

        assert_eq!(posted.stock().status(), StockStatus::Posted);
        assert_eq!(posted.stock().weight_grams(), None);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_posted_answer_keeps_the_weight_the_ticket_sent() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;

        let posted = apply(
            &world,
            &ticket,
            StockResult::Posted {
                movement_id: Uuid::now_v7(),
                negative_balance: None,
            },
        )
        .await
        .unwrap();

        assert_eq!(posted.stock().weight_grams(), Some(17_460_000));
        assert_eq!(
            world.store.actions()[0].after.as_ref().unwrap()["stock_weight_kg"],
            "17460"
        );
    }

    #[tokio::test]
    async fn a_rejection_keeps_any_code_inventory_sends() {
        for code in ["insufficient_stock", "invalid"] {
            let world = World::new().linked();
            let ticket = world.ticket_in(StockStatus::Requested).await;

            apply(
                &world,
                &ticket,
                StockResult::Rejected {
                    code: code.to_string(),
                },
            )
            .await
            .unwrap();

            let stored = world.store.ticket(ticket.id()).unwrap();
            assert_eq!(stored.stock().status(), StockStatus::Rejected);
            assert_eq!(stored.stock().rejection(), Some(code));
        }
    }

    #[tokio::test]
    async fn reversal_answers_end_reverted_or_back_in_the_stock() {
        let world = World::new().linked();
        let reversed = world.ticket_in(StockStatus::ReversalRequested).await;
        apply(&world, &reversed, StockResult::Reversed)
            .await
            .unwrap();
        let stored = world.store.ticket(reversed.id()).unwrap();
        assert_eq!(stored.stock().status(), StockStatus::Reverted);
        assert_eq!(stored.stock().movement_id(), None);

        let world = World::new().linked();
        let refused = world.ticket_in(StockStatus::ReversalRequested).await;
        apply(
            &world,
            &refused,
            StockResult::ReversalRejected {
                code: "invalid".to_string(),
                title_id: None,
            },
        )
        .await
        .unwrap();
        let stored = world.store.ticket(refused.id()).unwrap();
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        assert_eq!(stored.stock().rejection(), Some("invalid"));
    }

    #[tokio::test]
    async fn an_answer_out_of_its_waiting_status_is_ignored() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        let ignored = apply(
            &world,
            &ticket,
            StockResult::Rejected {
                code: "insufficient_stock".to_string(),
            },
        )
        .await;

        assert!(ignored.is_none());
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_undo_answered_without_the_residue_still_undoes_and_names_the_entry_left_behind() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let residue = TicketResidue::new(Uuid::now_v7(), Uuid::now_v7(), 600_000).unwrap();
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_residue(Some(ResidueAnswer::Recorded(residue)));
            ticket.revert().unwrap();
        });

        let response = usecase(&world)
            .handle(
                &system(world.company_id),
                ApplyStockResultRequest {
                    ticket_id: ticket.id(),
                    result: StockResult::Reversed,
                    inbox: inbox("weighing.TicketStockReversed"),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.residue_movement_id, Some(residue.movement_id()));
        let undone = response.data.unwrap();
        assert_eq!(undone.stock().status(), StockStatus::Reverted);
        assert_eq!(undone.stock().residue_answer(), None);
    }

    #[tokio::test]
    async fn the_residue_of_the_load_is_kept_and_audited_with_its_posting() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;
        let residue = TicketResidue::new(Uuid::now_v7(), Uuid::now_v7(), 600_000).unwrap();

        let posted = apply(
            &world,
            &ticket,
            StockResult::PostedIn {
                movement_id: Uuid::now_v7(),
                negative_balance: None,
                harvest: Some(None),
                residue: Some(ResidueAnswer::Recorded(residue)),
            },
        )
        .await
        .unwrap();

        assert_eq!(posted.stock().residue(), Some(residue));
        let action = &world.store.actions()[0];
        assert!(action.before.as_ref().unwrap().get("residue").is_none());
        assert_eq!(
            action.after.as_ref().unwrap()["residue"],
            json!({
                "movement_id": residue.movement_id(),
                "product_id": residue.product_id(),
                "weight_kg": "600",
            })
        );
    }

    #[tokio::test]
    async fn the_same_answer_delivered_twice_applies_once() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;
        let request = || ApplyStockResultRequest {
            ticket_id: ticket.id(),
            result: StockResult::Posted {
                movement_id: Uuid::nil(),
                negative_balance: None,
            },
            inbox: InboxEntry {
                event_id: Uuid::nil(),
                subscriber: "weighing.TicketStockPosted",
            },
        };

        usecase(&world)
            .handle(&system(world.company_id), request())
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(&system(world.company_id), request())
            .await
            .unwrap();

        assert!(again.data.is_none());
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_answer_about_a_ticket_of_another_company_changes_nothing() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;

        let applied = usecase(&world)
            .handle(
                &system(Uuid::now_v7()),
                ApplyStockResultRequest {
                    ticket_id: ticket.id(),
                    result: StockResult::Posted {
                        movement_id: Uuid::now_v7(),
                        negative_balance: None,
                    },
                    inbox: inbox("weighing.TicketStockPosted"),
                },
            )
            .await
            .unwrap();

        assert!(applied.data.is_none());
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
    }

    #[tokio::test]
    async fn only_the_system_applies_answers() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    ApplyStockResultRequest {
                        ticket_id: ticket.id(),
                        result: StockResult::Reversed,
                        inbox: inbox("weighing.TicketStockReversed"),
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    async fn reverting_by_a_person(world: &World) -> Ticket {
        let ticket = world.ticket_in(StockStatus::Posted).await;
        world.detect_removal(ticket.id());
        world.give_removal_reason(ticket.id(), "duplicate");
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .revert_scale_removal(Uuid::now_v7(), chrono::Utc::now())
                .unwrap();
        });
        world.store.forget_writes();
        world.store.ticket(ticket.id()).unwrap()
    }

    #[tokio::test]
    async fn a_reversal_asked_from_the_review_excludes_the_ticket_once_the_stock_answers() {
        let world = World::new().linked();
        let ticket = reverting_by_a_person(&world).await;

        let reverted = apply(&world, &ticket, StockResult::Reversed).await.unwrap();

        assert_eq!(reverted.stock().status(), StockStatus::Reverted);
        let removal = reverted.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::Excluded);
        assert!(reverted.held_by_scale_removal());
        let actions: Vec<String> = world
            .store
            .actions()
            .into_iter()
            .map(|a| a.action)
            .collect();
        assert_eq!(
            actions,
            [
                "weighing.ticket.apply_stock_result",
                "weighing.ticket.scale_removal_excluded"
            ]
        );
    }

    #[tokio::test]
    async fn a_refused_reversal_goes_back_to_review_with_the_refusal_as_reason() {
        let world = World::new().linked();
        let ticket = reverting_by_a_person(&world).await;

        let refused = apply(
            &world,
            &ticket,
            StockResult::ReversalRejected {
                code: "insufficient_stock".to_string(),
                title_id: None,
            },
        )
        .await
        .unwrap();

        assert_eq!(refused.stock().status(), StockStatus::Posted);
        let removal = refused.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert!(removal.reasons().contains(&ReviewReason::InsufficientStock));
        let to_review = &world.store.actions()[1];
        assert_eq!(to_review.action, "weighing.ticket.scale_removal_to_review");
        assert_eq!(to_review.subject_ids, [world.magno]);
        assert!(
            refused
                .pending_scale_removal()
                .unwrap()
                .resolved_by_user_id()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_reversal_asked_before_the_deletion_leaves_the_episode_in_review() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::ReversalRequested).await;
        world.detect_removal(ticket.id());
        let ticket = world.store.ticket(ticket.id()).unwrap();

        let reverted = apply(&world, &ticket, StockResult::Reversed).await.unwrap();

        assert_eq!(
            reverted.pending_scale_removal().unwrap().status(),
            ScaleRemovalStatus::InReview
        );
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_reversal_refused_for_another_code_goes_to_review_as_stock_rejected() {
        let world = World::new().linked();
        let ticket = reverting_by_a_person(&world).await;

        let refused = apply(
            &world,
            &ticket,
            StockResult::ReversalRejected {
                code: "movement_not_found".to_string(),
                title_id: None,
            },
        )
        .await
        .unwrap();

        let removal = refused.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert!(removal.reasons().contains(&ReviewReason::StockRejected));
        assert!(!removal.reasons().contains(&ReviewReason::InsufficientStock));
        assert_eq!(
            removal.events().last().unwrap().kind(),
            RemovalEventKind::ToReview
        );
    }

    #[tokio::test]
    async fn the_same_answer_twice_moves_the_episode_once() {
        let world = World::new().linked();
        let ticket = reverting_by_a_person(&world).await;
        let entry = inbox("weighing.TicketStockReversed");
        let answer = || ApplyStockResultRequest {
            ticket_id: ticket.id(),
            result: StockResult::Reversed,
            inbox: InboxEntry {
                event_id: entry.event_id,
                subscriber: entry.subscriber,
            },
        };

        usecase(&world)
            .handle(&system(world.company_id), answer())
            .await
            .unwrap();
        let once = world.store.ticket(ticket.id()).unwrap();
        let actions = world.store.actions().len();
        let second = usecase(&world)
            .handle(&system(world.company_id), answer())
            .await
            .unwrap();

        assert!(second.data.is_none());
        assert_eq!(world.store.actions().len(), actions);
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().scale_removals(),
            once.scale_removals()
        );
        let kinds: Vec<_> = once
            .pending_scale_removal()
            .unwrap()
            .events()
            .iter()
            .map(|event| event.kind())
            .collect();
        assert_eq!(
            kinds
                .iter()
                .filter(|kind| **kind == RemovalEventKind::Reversed)
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn an_answer_for_a_ticket_returned_at_the_scale_leaves_the_closed_episode_alone() {
        let world = World::new().linked();
        let ticket = reverting_by_a_person(&world).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            let report = crate::enterprise::value_objects::presence::PresenceReport::new(
                Some(true),
                Some(&(chrono::Utc::now() - chrono::Duration::seconds(5)).to_rfc3339()),
                None,
                false,
            )
            .unwrap()
            .settle(chrono::Utc::now())
            .unwrap();
            let step = ticket
                .report_presence(
                    &report,
                    &crate::enterprise::value_objects::scale_review::ReviewGates::default(),
                    chrono::Utc::now(),
                )
                .unwrap();
            ticket.apply_presence(&step);
        });
        let ticket = world.store.ticket(ticket.id()).unwrap();

        let reverted = apply(&world, &ticket, StockResult::Reversed).await.unwrap();

        assert_eq!(reverted.stock().status(), StockStatus::Reverted);
        assert_eq!(
            reverted.latest_scale_removal().unwrap().status(),
            ScaleRemovalStatus::Returned
        );
        assert!(!reverted.held_by_scale_removal());
    }

    #[tokio::test]
    async fn a_refused_reversal_back_in_review_tells_the_responsible_unless_told_today() {
        for (told_hours_ago, messages) in [(25, 1), (2, 0)] {
            let world = World::new().linked();
            let ticket = reverting_by_a_person(&world).await;
            world.store.update_ticket(ticket.id(), |ticket| {
                let mut removal = ticket.pending_scale_removal().unwrap().clone();
                removal.mark_notified(chrono::Utc::now() - chrono::Duration::hours(told_hours_ago));
                ticket.replace_scale_removal_for_test(removal);
            });
            let ticket = world.store.ticket(ticket.id()).unwrap();

            apply(
                &world,
                &ticket,
                StockResult::ReversalRejected {
                    code: "insufficient_stock".to_string(),
                    title_id: None,
                },
            )
            .await
            .unwrap();

            assert_eq!(
                world
                    .store
                    .published::<shared_kernel::events::TicketScaleRemovalToReview>()
                    .len(),
                messages
            );
        }
    }

    async fn back_while_the_system_reverses(world: &World) -> Ticket {
        let ticket = world.ticket_in(StockStatus::Posted).await;
        world.detect_open_removal(ticket.id());
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .resolve_scale_removal(Vec::new(), &[], chrono::Utc::now())
                .unwrap();
            let report = crate::enterprise::value_objects::presence::PresenceReport::new(
                Some(true),
                Some(&(chrono::Utc::now() - chrono::Duration::seconds(5)).to_rfc3339()),
                None,
                false,
            )
            .unwrap()
            .settle(chrono::Utc::now())
            .unwrap();
            let step = ticket
                .report_presence(
                    &report,
                    &crate::enterprise::value_objects::scale_review::ReviewGates::default(),
                    chrono::Utc::now(),
                )
                .unwrap();
            ticket.apply_presence(&step);
        });
        world.store.forget_writes();
        world.store.ticket(ticket.id()).unwrap()
    }

    #[tokio::test]
    async fn a_reversal_by_a_person_after_the_systems_was_refused_opens_no_review() {
        let world = World::new().linked();
        let ticket = back_while_the_system_reverses(&world).await;
        let posted = apply(
            &world,
            &ticket,
            StockResult::ReversalRejected {
                code: "insufficient_stock".to_string(),
                title_id: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(posted.stock().status(), StockStatus::Posted);
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.revert().unwrap();
        });
        let ticket = world.store.ticket(ticket.id()).unwrap();

        let reverted = apply(&world, &ticket, StockResult::Reversed).await.unwrap();

        assert_eq!(reverted.stock().status(), StockStatus::Reverted);
        assert!(reverted.pending_scale_removal().is_none());
        assert_eq!(
            reverted.latest_scale_removal().unwrap().status(),
            ScaleRemovalStatus::Returned
        );
    }

    #[tokio::test]
    async fn a_ticket_back_at_the_scale_while_reverted_by_the_system_goes_to_review_once_reversed()
    {
        let world = World::new().linked();
        let ticket = back_while_the_system_reverses(&world).await;

        let reverted = apply(&world, &ticket, StockResult::Reversed).await.unwrap();

        assert_eq!(reverted.stock().status(), StockStatus::Reverted);
        let removal = reverted.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert!(removal.reversed_at().is_some());
        assert!(removal.returned_at().is_none());
        assert!(
            world
                .store
                .published::<shared_kernel::events::TicketStockRequested>()
                .is_empty()
        );
        assert_eq!(
            world
                .store
                .published::<shared_kernel::events::TicketScaleRemovalToReview>()
                .len(),
            1
        );
        assert_eq!(
            world
                .store
                .actions()
                .iter()
                .map(|action| action.action.as_str())
                .collect::<Vec<_>>(),
            [
                "weighing.ticket.apply_stock_result",
                "weighing.ticket.scale_removal_to_review"
            ]
        );
    }
}
