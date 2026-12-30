use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    MARK_REASON, TicketAliasMap, TicketLabels, TicketSources, ensure_old_one_reviewed,
    stock_and_mark_json, stock_requested,
};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::reason::Reason;

pub struct UndoDoNotPostRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct UndoDoNotPostResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct UndoDoNotPostUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl UndoDoNotPostUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoDoNotPostRequest,
    ) -> Result<UndoDoNotPostResponse, UseCaseError> {
        actor.require("ticket:update")?;
        actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let reason = Reason::of_mark(&request.reason)?;
        ensure_old_one_reviewed(self.ticket_repository.as_ref(), &ticket).await?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let before = stock_and_mark_json(&ticket);
        let events: Vec<_> = ticket
            .undo_do_not_post(&aliases.links(&ticket))?
            .map(|sent| stock_requested(actor, &ticket, sent))
            .into_iter()
            .collect();
        let mut after = stock_and_mark_json(&ticket);
        after["undo_reason"] = json!(reason.as_str());
        let action = ActionPerformed::new(
            actor,
            "weighing.ticket.do_not_post_undone",
            "ticket",
            ticket.id(),
        )
        .before(before)
        .after(after)
        .personal_fields(vec![MARK_REASON.to_string(), "/undo_reason".to_string()])
        .subject_ids(aliases.partner_ids(&ticket));
        let ticket = self
            .ticket_repository
            .save(&ticket, &action, &events)
            .await?
            .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(UndoDoNotPostResponse {
            data: ticket,
            labels,
        })
    }
}
