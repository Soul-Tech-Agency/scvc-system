use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, TicketStockReversalRequested};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    TicketAliasMap, TicketLabels, TicketSources, apply_scale_change, ensure_no_live_encontro,
    scale_change_action, stock_json,
};
use crate::application::ports::encontro_directory::EncontroDirectory;
use crate::application::repositories::traits::ticket_repository::{Recorded, TicketRepository};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::scale_review::ScaleChangeStatus;
use crate::enterprise::value_objects::weights::moment;

pub struct DecideScaleChangeRequest {
    pub id: Uuid,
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
    encontros: Arc<dyn EncontroDirectory>,
}

impl DecideScaleChangeUseCase {
    pub fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        sources: TicketSources,
        decision: ScaleChangeDecision,
        encontros: Arc<dyn EncontroDirectory>,
    ) -> Self {
        Self {
            ticket_repository,
            sources,
            decision,
            encontros,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DecideScaleChangeRequest,
    ) -> Result<DecideScaleChangeResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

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
                ticket.decline_scale_change(user_id, now)?;
            }
            ScaleChangeDecision::Apply => {
                if let Some(movement_id) = ticket.apply_scale_change_in_review(user_id, now)? {
                    ensure_no_live_encontro(
                        self.encontros.as_ref(),
                        actor.company_id(),
                        Some(movement_id),
                    )
                    .await?;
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
        self.ticket_repository
            .save_scale_change_resolution(&ticket, &records, None, None)
            .await?;

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(DecideScaleChangeResponse {
            data: ticket,
            labels,
        })
    }
}
