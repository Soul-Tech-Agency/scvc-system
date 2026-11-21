mod purged;
mod stock_result;

use std::error::Error;
use std::sync::Arc;

use shared_kernel::events::{Event, EventEnvelope, EventSubscriber};
use sqlx::PgPool;

use crate::application::usecases::participant_alias::unlink_partner::UnlinkPartnerUseCase;
use crate::application::usecases::product_alias::unlink_product::UnlinkProductUseCase;
use crate::application::usecases::stock::apply::ApplyStockResultUseCase;
use crate::infra::database::{PgAliasRepository, PgTicketRepository};

pub(crate) fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let aliases = Arc::new(PgAliasRepository::new(pool.clone()));
    let tickets = Arc::new(PgTicketRepository::new(pool));
    let apply = Arc::new(ApplyStockResultUseCase::new(tickets));
    vec![
        Arc::new(purged::PartnerPurgedSubscriber::new(
            UnlinkPartnerUseCase::new(aliases.clone()),
        )),
        Arc::new(purged::ProductPurgedSubscriber::new(
            UnlinkProductUseCase::new(aliases),
        )),
        Arc::new(stock_result::StockResultSubscriber::posted(apply.clone())),
        Arc::new(stock_result::StockResultSubscriber::rejected(apply.clone())),
        Arc::new(stock_result::StockResultSubscriber::reversed(apply.clone())),
        Arc::new(stock_result::StockResultSubscriber::reversal_rejected(
            apply,
        )),
    ]
}

pub(crate) fn decode<E: Event>(event: &EventEnvelope) -> Result<E, Box<dyn Error + Send + Sync>> {
    event
        .decode::<E>()
        .map_err(|_| format!("invalid {} payload", E::TYPE).into())
}
