mod account_repository;
mod board_price_repository;
mod category_repository;
mod freight_repository;
mod input_purchase_repository;
mod operation_writer;
mod purchase_repository;
mod sale_repository;
mod settings_repository;
mod settlement_repository;
mod title_repository;
mod transaction_repository;
mod withdrawal_repository;
mod writes;

pub(crate) use account_repository::PgAccountRepository;
pub(crate) use board_price_repository::PgBoardPriceRepository;
pub(crate) use category_repository::PgCategoryRepository;
pub(crate) use freight_repository::PgFreightRepository;
pub(crate) use input_purchase_repository::PgInputPurchaseRepository;
pub(crate) use operation_writer::PgOperationWriter;
pub(crate) use purchase_repository::PgPurchaseRepository;
pub(crate) use sale_repository::PgSaleRepository;
pub(crate) use settings_repository::PgSettingsRepository;
pub(crate) use settlement_repository::PgSettlementRepository;
pub(crate) use title_repository::PgTitleRepository;
pub(crate) use transaction_repository::PgTransactionRepository;
pub(crate) use withdrawal_repository::PgWithdrawalRepository;

use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::PgConnection;

use crate::application::repositories::{Outcome, Refusal};

pub(crate) const INBOX: &str = "finance.inbox";

pub(crate) fn refuse_conflict<T>(
    error: RepositoryError,
    constraint: &str,
    refusal: Refusal,
) -> Result<Outcome<T>, RepositoryError> {
    match error {
        RepositoryError::Conflict(name) if name == constraint => Ok(Outcome::Refused(refusal)),
        other => Err(other),
    }
}

pub(crate) fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

pub(crate) fn stale(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
}

pub(crate) async fn record(
    conn: &mut PgConnection,
    actions: &[ActionPerformed],
    events: &[EventEnvelope],
) -> Result<(), RepositoryError> {
    match actions.split_first() {
        Some((first, rest)) => {
            outbox::enqueue(conn, first, events).await?;
            for action in rest {
                outbox::enqueue(conn, action, &[]).await?;
            }
            Ok(())
        }
        None => outbox::enqueue_events(conn, events).await,
    }
}

#[cfg(test)]
mod tests;
