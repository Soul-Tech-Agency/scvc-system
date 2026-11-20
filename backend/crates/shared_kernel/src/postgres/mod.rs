pub mod inbox;
pub mod outbox;

use crate::error::RepositoryError;

fn repository_error(error: sqlx::Error) -> RepositoryError {
    match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            RepositoryError::Conflict(database.constraint().unwrap_or_default().to_string())
        }
        _ => RepositoryError::Unexpected(Box::new(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_database_error_is_unexpected() {
        assert!(matches!(
            repository_error(sqlx::Error::RowNotFound),
            RepositoryError::Unexpected(_)
        ));
    }
}
