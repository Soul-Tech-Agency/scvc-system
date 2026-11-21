pub mod inbox;
pub mod outbox;

use crate::error::RepositoryError;

const EXCLUSION_VIOLATION: &str = "23P01";

impl From<sqlx::Error> for RepositoryError {
    fn from(error: sqlx::Error) -> Self {
        match &error {
            sqlx::Error::Database(database)
                if database.is_unique_violation()
                    || database.code().as_deref() == Some(EXCLUSION_VIOLATION) =>
            {
                Self::Conflict(database.constraint().unwrap_or_default().to_string())
            }
            _ => Self::Unexpected(Box::new(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_database_error_is_unexpected() {
        assert!(matches!(
            RepositoryError::from(sqlx::Error::RowNotFound),
            RepositoryError::Unexpected(_)
        ));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn unique_violation_is_a_conflict_with_the_constraint_name(pool: sqlx::PgPool) {
        sqlx::query("CREATE TABLE things (name TEXT CONSTRAINT things_name_key UNIQUE)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO things VALUES ('a')")
            .execute(&pool)
            .await
            .unwrap();

        let error = sqlx::query("INSERT INTO things VALUES ('a')")
            .execute(&pool)
            .await
            .unwrap_err();

        assert!(matches!(
            RepositoryError::from(error),
            RepositoryError::Conflict(name) if name == "things_name_key"
        ));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn exclusion_violation_is_a_conflict_with_the_constraint_name(pool: sqlx::PgPool) {
        sqlx::query(
            "CREATE TABLE spans (period int4range, \
             CONSTRAINT spans_no_overlap EXCLUDE USING gist (period WITH &&))",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO spans VALUES ('[1,10)')")
            .execute(&pool)
            .await
            .unwrap();

        let error = sqlx::query("INSERT INTO spans VALUES ('[5,15)')")
            .execute(&pool)
            .await
            .unwrap_err();

        assert!(matches!(
            RepositoryError::from(error),
            RepositoryError::Conflict(name) if name == "spans_no_overlap"
        ));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn other_database_errors_are_unexpected(pool: sqlx::PgPool) {
        let error = sqlx::query("SELECT * FROM missing_table")
            .execute(&pool)
            .await
            .unwrap_err();

        assert!(matches!(
            RepositoryError::from(error),
            RepositoryError::Unexpected(_)
        ));
    }
}
