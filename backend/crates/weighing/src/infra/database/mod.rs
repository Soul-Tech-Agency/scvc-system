mod alias_repository;
mod scale_repository;
mod ticket_repository;

pub(crate) use alias_repository::PgAliasRepository;
pub(crate) use scale_repository::PgScaleRepository;
pub(crate) use ticket_repository::PgTicketRepository;

use shared_kernel::{DomainError, RepositoryError};

pub(crate) const INBOX: &str = "weighing.inbox";

pub(crate) fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

#[cfg(test)]
mod tests;
