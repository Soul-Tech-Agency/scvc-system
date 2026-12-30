use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, TicketStockReversalRequested};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    TicketAliasMap, TicketLabels, TicketSources, apply_scale_change, ensure_old_one_reviewed,
    month_closed, scale_change_action, stock_json,
};
use crate::application::repositories::traits::ticket_repository::{Recorded, TicketRepository};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::reason::Reason;
use crate::enterprise::value_objects::scale_review::ScaleChangeStatus;
use crate::enterprise::value_objects::weights::moment;

pub struct DecideScaleChangeRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct DecideScaleChangeResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleChangeDecision {
    Apply,
    Decline,
}

pub struct DecideScaleChangeUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    decision: ScaleChangeDecision,
}

impl DecideScaleChangeUseCase {
    pub fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        sources: TicketSources,
        decision: ScaleChangeDecision,
    ) -> Self {
        Self {
            ticket_repository,
            sources,
            decision,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DecideScaleChangeRequest,
    ) -> Result<DecideScaleChangeResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        let reason = Reason::of_mark(&request.reason)?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let before = ticket.pending_scale_change().cloned();
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let now = moment(Utc::now());
        let stock_before = stock_json(&ticket);
        let mut records = Vec::new();
        match self.decision {
            ScaleChangeDecision::Decline => {
                ticket.decline_scale_change(user_id, &reason, now)?;
            }
            ScaleChangeDecision::Apply => {
                if let Some(month) = before
                    .as_ref()
                    .and_then(|change| aliases.closed_for_change(&ticket, change))
                {
                    return Err(month_closed(month));
                }
                if ticket.awaits_open_month() {
                    ensure_old_one_reviewed(self.ticket_repository.as_ref(), &ticket).await?;
                }
                if let Some(movement_id) =
                    ticket.apply_scale_change_in_review(user_id, &reason, now)?
                {
                    records.push(Recorded {
                        action: ActionPerformed::new(
                            actor,
                            "weighing.ticket.revert",
                            "ticket",
                            ticket.id(),
                        )
                        .before(stock_before)
                        .after(stock_json(&ticket)),
                        events: vec![EventEnvelope::new(
                            actor,
                            &TicketStockReversalRequested {
                                residue_movement_id: ticket.stock().residue_movement_id(),
                                ticket_id: ticket.id(),
                                company_id: ticket.company_id(),
                                movement_id,
                            },
                        )],
                    });
                }
            }
        }
        let after = ticket
            .scale_changes()
            .iter()
            .find(|change| Some(change.id()) == before.as_ref().map(|before| before.id()))
            .cloned()
            .ok_or(UseCaseError::NotFound("scale_change"))?;
        let name = match after.status() {
            ScaleChangeStatus::Declined => "weighing.ticket.scale_change_declined",
            ScaleChangeStatus::Reverting => "weighing.ticket.scale_change_reversal_requested",
            _ => "weighing.ticket.scale_change_applied",
        };
        if after.status() == ScaleChangeStatus::Applied {
            records.push(apply_scale_change(actor, &mut ticket, &after, &aliases)?);
        } else {
            records.insert(
                0,
                Recorded::action(scale_change_action(
                    actor,
                    name,
                    &ticket,
                    before.as_ref(),
                    &after,
                    &aliases,
                )),
            );
        }
        let ticket = self
            .ticket_repository
            .save_scale_change_resolution(&ticket, &records, None, None)
            .await?
            .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(DecideScaleChangeResponse {
            data: ticket,
            labels,
        })
    }
}
