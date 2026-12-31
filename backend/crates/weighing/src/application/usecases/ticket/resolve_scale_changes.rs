use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, ScaleReviewKind};
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};

use super::{
    AliasReaders, TicketAliasMap, reversal_requested, review_notice, scale_change_action,
    stock_json,
};
use crate::application::ports::ticket_link_directory::TicketLinkDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    CapNotice, DueRemoval, Recorded, ReversalCap, TicketKey, TicketRepository,
};
use crate::application::usecases::require_system_caller;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_change::ScaleChange;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::scale_review::{
    ReviewReason, ScaleChangeStatus, ScaleRemovalStatus, daily_cap,
};
use crate::enterprise::value_objects::ticket_link::TicketLink;
use crate::enterprise::value_objects::weights::moment;
use shared_kernel::events::ScaleAutoReversalCapReached;

const BATCH: i64 = 100;
const PAGES_PER_RUN: usize = 10;
const CAUSE: &str = "scale_change";

pub struct ResolveScaleChangesRequest {
    /// The last change the run before this one tried; `None` starts from the oldest.
    pub after: Option<DueRemoval>,
}

pub struct ResolveScaleChangesResponse {
    pub data: Vec<Ticket>,
    /// The last change this run tried; `None` when it reached the end of the list.
    pub stopped_after: Option<DueRemoval>,
}

pub struct ResolveScaleChangesUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    scales: Arc<dyn ScaleRepository>,
    aliases: AliasReaders,
    links: Arc<dyn TicketLinkDirectory>,
    pub(super) batch: i64,
    pub(super) pages_per_run: usize,
}

/// The reasons a change waits for a person before any link is read: the
/// harvest the repost would need is unknown, or the new date falls in
/// another harvest; the scale's switch is off since before the change; or
/// the change happened at the scale before the switch was turned on.
pub fn gate_reasons(ticket: &Ticket, change: &ScaleChange, scale: &Scale) -> Vec<ReviewReason> {
    let mut reasons = Vec::new();
    match ticket.pinned_harvest() {
        None => reasons.push(ReviewReason::HarvestUnknown),
        Some(pinned) if change.changes_date() => match change.date_harvest() {
            None => reasons.push(ReviewReason::HarvestUnknown),
            Some(harvest) if harvest != pinned => reasons.push(ReviewReason::DateOtherHarvest),
            Some(_) => {}
        },
        Some(_) => {}
    }
    match scale.auto_resolve_since() {
        Some(since) if scale.auto_reversal_covers(change.detected_at()) => {
            let changed_at = change
                .changed_at_scale_at()
                .unwrap_or(ticket.second_weighing_at());
            if changed_at < since {
                reasons.push(ReviewReason::Backlog);
            }
        }
        _ => reasons.push(ReviewReason::AutoOff),
    }
    reasons
}

impl ResolveScaleChangesUseCase {
    pub fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        scales: Arc<dyn ScaleRepository>,
        aliases: AliasReaders,
        links: Arc<dyn TicketLinkDirectory>,
    ) -> Self {
        Self {
            ticket_repository,
            scales,
            aliases,
            links,
            batch: BATCH,
            pages_per_run: PAGES_PER_RUN,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ResolveScaleChangesRequest,
    ) -> Result<ResolveScaleChangesResponse, UseCaseError> {
        require_system_caller(caller)?;

        let mut resolved = Vec::new();
        let mut after = request.after;
        for _ in 0..self.pages_per_run {
            let due = self
                .ticket_repository
                .scale_changes_due(after, self.batch)
                .await?;
            after = due.last().copied();
            if after.is_none() {
                break;
            }
            for change in &due {
                let key = change.key;
                match self.resolve(caller, &key).await {
                    Ok(Some(ticket)) => resolved.push(ticket),
                    Ok(None) => {}
                    Err(error) => tracing::error!(
                        ticket_id = %key.id,
                        company_id = %key.company_id,
                        %error,
                        "the scale change could not be resolved; it is tried again next run"
                    ),
                }
            }
        }
        Ok(ResolveScaleChangesResponse {
            data: resolved,
            stopped_after: after,
        })
    }

    async fn resolve(
        &self,
        caller: &Caller,
        key: &TicketKey,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let actor = Actor::system(caller.request_id(), key.company_id);
        let Some(mut ticket) = self
            .ticket_repository
            .find_by_id(key.company_id, key.id)
            .await?
        else {
            return Ok(None);
        };
        let Some(change) = ticket.pending_scale_change().cloned() else {
            return Ok(None);
        };
        let now = moment(Utc::now());
        if change.owes_links() {
            return self.check_links(&actor, key, ticket, &change, now).await;
        }
        if !ticket.awaits_scale_change_resolution() || ticket.stock_in_flight() {
            return Ok(None);
        }
        let aliases = TicketAliasMap::load(&self.aliases, key.company_id, &[&ticket]).await?;

        if ticket.held_by_scale_removal() {
            let excluded_since = ticket.pending_scale_removal().is_some_and(|removal| {
                removal.status() == ScaleRemovalStatus::Excluded
                    && change.detected_at() <= removal.created_at()
            });
            if !excluded_since {
                return Ok(None);
            }
            let Some(after) = ticket.supersede_scale_change() else {
                return Ok(None);
            };
            let record = Recorded::action(scale_change_action(
                &actor,
                "weighing.ticket.scale_change_superseded",
                &ticket,
                Some(&change),
                &after,
                &aliases,
            ));
            return self.save(ticket, vec![record], None, None).await;
        }
        let Some(scale) = self
            .scales
            .find_any(key.company_id, ticket.scale_id())
            .await?
        else {
            return Ok(None);
        };

        let gates = gate_reasons(&ticket, &change, &scale);
        let Some(links) = self.read_links(key).await else {
            return Ok(None);
        };
        let month_closed = aliases.closed_for_change(&ticket, &change).is_some();
        let free = gates.is_empty() && links.is_empty() && !month_closed;
        let (cap, cap_reached) = if free {
            self.cap(&scale, now).await?
        } else {
            (0, false)
        };

        let mut records = Vec::new();
        let mut cap_notice = None;
        let mut review_noticed = false;
        let mut reversal_cap = None;
        let after = if !free || cap_reached {
            let mut reasons = gates;
            if month_closed {
                reasons.push(ReviewReason::MonthClosed);
            }
            if !links.is_empty() {
                reasons.push(ReviewReason::Linked);
            }
            if cap_reached {
                reasons.push(ReviewReason::DailyCap);
            }
            let Some(after) = ticket.send_scale_change_to_review(&reasons, links, now) else {
                return Ok(None);
            };
            review_noticed = ticket.notify_scale_change_review(now);
            if cap_reached && scale.cap_notice_due(now) {
                cap_notice = Some(CapNotice {
                    scale_id: scale.id(),
                    at: now,
                });
            }
            after
        } else {
            let stock_before = stock_json(&ticket);
            let Some(movement_id) = ticket.revert_for_scale_change(now)? else {
                return Ok(None);
            };
            reversal_cap = Some(ReversalCap {
                scale_id: scale.id(),
                limit: cap,
                at: now,
            });
            let mut action =
                ActionPerformed::new(&actor, "weighing.ticket.revert", "ticket", ticket.id())
                    .before(stock_before)
                    .after(stock_json(&ticket));
            if let Some(after) = action.after.as_mut() {
                after["cause"] = json!(CAUSE);
            }
            records.push(Recorded {
                action,
                events: vec![reversal_requested(&actor, &ticket, movement_id)],
            });
            ticket
                .pending_scale_change()
                .cloned()
                .ok_or(UseCaseError::NotFound("scale_change"))?
        };
        let name = match after.status() {
            ScaleChangeStatus::Reverting => "weighing.ticket.scale_change_reversal_requested",
            _ => "weighing.ticket.scale_change_to_review",
        };
        let mut events = Vec::new();
        if review_noticed {
            events.push(review_notice(
                &actor,
                &scale,
                &ticket,
                ScaleReviewKind::Change,
            ));
        }
        if cap_notice.is_some() {
            events.push(EventEnvelope::new(
                &actor,
                &ScaleAutoReversalCapReached {
                    company_id: scale.company_id(),
                    scale_id: scale.id(),
                    scale_name: scale.name().to_string(),
                    daily_cap: cap,
                },
            ));
        }
        records.insert(
            0,
            Recorded {
                action: scale_change_action(&actor, name, &ticket, Some(&change), &after, &aliases),
                events,
            },
        );
        self.save(ticket, records, cap_notice, reversal_cap).await
    }

    async fn read_links(&self, key: &TicketKey) -> Option<Vec<TicketLink>> {
        self.links
            .links(key.company_id, key.id)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    ticket_id = %key.id,
                    company_id = %key.company_id,
                    %error,
                    "the ticket's links could not be read; the change waits for the next run"
                );
            })
            .ok()
    }

    async fn check_links(
        &self,
        actor: &Actor,
        key: &TicketKey,
        mut ticket: Ticket,
        change: &ScaleChange,
        now: DateTime<Utc>,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let Some(links) = self.read_links(key).await else {
            return Ok(None);
        };
        let Some(after) = ticket.check_scale_change_links(links, now) else {
            return Ok(None);
        };
        let aliases = TicketAliasMap::load(&self.aliases, key.company_id, &[&ticket]).await?;
        let record = Recorded::action(scale_change_action(
            actor,
            "weighing.ticket.scale_change_links_checked",
            &ticket,
            Some(change),
            &after,
            &aliases,
        ));
        self.save(ticket, vec![record], None, None).await
    }

    async fn cap(&self, scale: &Scale, now: DateTime<Utc>) -> Result<(i64, bool), UseCaseError> {
        let volume = self
            .scales
            .auto_reversal_volumes(scale.company_id(), &[scale.id()], now)
            .await?
            .remove(&scale.id())
            .unwrap_or_default();
        let cap = daily_cap(volume.tickets, volume.days_with_tickets);
        Ok((cap, volume.used_last_24h >= cap))
    }

    async fn save(
        &self,
        ticket: Ticket,
        records: Vec<Recorded>,
        cap_notice: Option<CapNotice>,
        reversal_cap: Option<ReversalCap>,
    ) -> Result<Option<Ticket>, UseCaseError> {
        match self
            .ticket_repository
            .save_scale_change_resolution(&ticket, &records, cap_notice, reversal_cap)
            .await
        {
            Ok(held) => Ok(Some(held.unwrap_or(ticket))),
            Err(RepositoryError::Conflict(_)) => {
                tracing::warn!(
                    ticket_id = %ticket.id(),
                    "ticket changed while its scale change was resolved; tried again next run"
                );
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
}
