pub(crate) mod fingerprint;
pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod repost;
pub(crate) mod revert;
pub(crate) mod summary;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::TicketRepository;
use crate::enterprise::entities::{StockLinks, Ticket};

pub(crate) async fn find_with_links(
    repository: &Arc<dyn TicketRepository>,
    actor: &Actor,
    id: Uuid,
) -> Result<(Ticket, StockLinks), UseCaseError> {
    repository
        .find_with_links(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("ticket"))
}

pub(crate) async fn current(
    repository: &Arc<dyn TicketRepository>,
    actor: &Actor,
    id: Uuid,
) -> Result<Ticket, UseCaseError> {
    repository
        .find_by_id(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("ticket"))
}
