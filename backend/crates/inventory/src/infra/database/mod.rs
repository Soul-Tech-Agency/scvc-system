mod harvest_repository;
mod movement_repository;
mod product_repository;
mod stock_balance_repository;

pub(crate) use harvest_repository::PgHarvestRepository;
pub(crate) use movement_repository::PgMovementRepository;
pub(crate) use product_repository::PgProductRepository;
pub(crate) use stock_balance_repository::PgStockBalanceRepository;

use shared_kernel::{DomainError, RepositoryError};

use crate::application::repositories::{Outcome, Refusal};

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

#[cfg(test)]
mod tests;
