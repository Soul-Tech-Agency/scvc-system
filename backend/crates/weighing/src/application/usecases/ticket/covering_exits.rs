use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketAliasMap, TicketSources, unique};
use crate::application::repositories::traits::ticket_repository::{CoveringExit, TicketRepository};
use crate::enterprise::entities::ticket::Ticket;

pub struct ListCoveringExitsRequest {
    pub id: Uuid,
}

/// An exit that can cover the ticket (#150 AC-3).
pub struct ExitOption {
    pub exit: CoveringExit,
    /// The ticket deleted at the scale, of the same load, that gives its exit to
    /// this one when it is chosen (AC-19); its weight counts as free.
    pub moved_from: Option<Uuid>,
    pub free_grams: i64,
    /// The ticket's weight minus `free_grams`.
    pub difference_grams: i64,
}

pub struct ListCoveringExitsResponse {
    pub data: Vec<ExitOption>,
    pub partners: HashMap<Uuid, String>,
    /// Only the 50 nearest of each kind are read.
    pub has_more: bool,
}

pub struct ListCoveringExitsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

/// The ticket the exit covers that may give it to `ticket`: deleted at the scale
/// and of the same load.
fn moves_from(exit: &CoveringExit, ticket: &Ticket) -> Option<Uuid> {
    let load_key = ticket.load_key()?;
    exit.covers
        .iter()
        .find(|covered| {
            covered.removed_at_scale && covered.load_key.as_deref() == Some(load_key.as_str())
        })
        .map(|covered| covered.ticket_id)
}

impl ListCoveringExitsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCoveringExitsRequest,
    ) -> Result<ListCoveringExitsResponse, UseCaseError> {
        actor.require("ticket:update")?;
        actor.require("ticket:read")?;
        actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let links = aliases.links(&ticket);
        ticket.ensure_coverable(&links)?;
        let Available {
            options: data,
            has_more,
            ..
        } = available(self.ticket_repository.as_ref(), &ticket, links.product_id).await?;

        let partner_ids = unique(data.iter().filter_map(|option| option.exit.partner_id));
        let partners = if partner_ids.is_empty() {
            HashMap::new()
        } else {
            self.sources
                .partners
                .names(actor.company_id(), &partner_ids)
                .await?
        };
        Ok(ListCoveringExitsResponse {
            data,
            partners,
            has_more,
        })
    }
}

/// The exits with something left for `ticket`, the ones it would take from a
/// ticket deleted at the scale first, then the nearest in date.
#[derive(Default)]
pub struct Available {
    pub options: Vec<ExitOption>,
    /// There are more exits than the ones read.
    pub has_more: bool,
    /// Exits were read and none has anything left.
    pub all_used: bool,
}

pub async fn available(
    tickets: &dyn TicketRepository,
    ticket: &Ticket,
    product_id: Option<Uuid>,
) -> Result<Available, UseCaseError> {
    let Some(product_id) = product_id else {
        return Ok(Available::default());
    };
    let nearest = tickets
        .covering_exits(ticket.company_id(), product_id, ticket.second_weighing_at())
        .await?;
    let any_read = !nearest.exits.is_empty();
    let mut options: Vec<ExitOption> = nearest
        .exits
        .into_iter()
        .map(|exit| {
            let moved_from = moves_from(&exit, ticket);
            let free_grams = exit.free_grams(moved_from);
            ExitOption {
                moved_from,
                free_grams,
                difference_grams: ticket.final_weight_grams() - free_grams,
                exit,
            }
        })
        .filter(|option| option.free_grams > 0)
        .collect();
    options.sort_by_key(|option| option.moved_from.is_none());
    Ok(Available {
        all_used: any_read && options.is_empty(),
        options,
        has_more: nearest.has_more,
    })
}
