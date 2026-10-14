pub mod inbox;
pub mod outbox;

use crate::error::RepositoryError;

impl From<sqlx::Error> for RepositoryError {
    fn from(error: sqlx::Error) -> Self {
        match &error {
            sqlx::Error::Database(database) if database.is_unique_violation() => {
                RepositoryError::Conflict(
                    database
                        .constraint()
                        .unwrap_or("unique_violation")
                        .to_string(),
                )
            }
            _ => RepositoryError::Unexpected(Box::new(error)),
        }
    }
}

#[cfg(test)]
pub(crate) async fn create_outbox(pool: &sqlx::PgPool) {
    let mut migrator = sqlx::migrate!("../../app/migrations");
    migrator.create_schema("outbox");
    migrator.run(pool).await.unwrap();
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;

    #[sqlx::test(migrations = false)]
    async fn unique_violation_becomes_conflict_with_the_constraint(pool: PgPool) {
        sqlx::raw_sql(
            "CREATE TABLE public.people (email TEXT CONSTRAINT people_email_key UNIQUE);
             INSERT INTO public.people (email) VALUES ('maria@example.com');",
        )
        .execute(&pool)
        .await
        .unwrap();

        let error: RepositoryError =
            sqlx::query("INSERT INTO public.people (email) VALUES ('maria@example.com')")
                .execute(&pool)
                .await
                .unwrap_err()
                .into();

        assert!(
            matches!(error, RepositoryError::Conflict(constraint) if constraint == "people_email_key")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn partial_unique_index_conflicts_only_among_records_not_removed(pool: PgPool) {
        sqlx::raw_sql(
            "CREATE TABLE public.partners (
               id         SERIAL PRIMARY KEY,
               document   TEXT NOT NULL,
               deleted_at TIMESTAMPTZ
             );
             CREATE UNIQUE INDEX partners_document_key ON public.partners (document) WHERE deleted_at IS NULL;
             INSERT INTO public.partners (document, deleted_at) VALUES ('52998224725', now());",
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query("INSERT INTO public.partners (document) VALUES ('52998224725')")
            .execute(&pool)
            .await
            .unwrap();
        let error: RepositoryError =
            sqlx::query("INSERT INTO public.partners (document) VALUES ('52998224725')")
                .execute(&pool)
                .await
                .unwrap_err()
                .into();

        assert!(
            matches!(error, RepositoryError::Conflict(constraint) if constraint == "partners_document_key")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn not_null_and_check_violations_are_unexpected_not_conflicts(pool: PgPool) {
        sqlx::raw_sql(
            "CREATE TABLE public.items (
               name TEXT NOT NULL,
               qty  INT CHECK (qty > 0)
             );",
        )
        .execute(&pool)
        .await
        .unwrap();

        let not_null: RepositoryError =
            sqlx::query("INSERT INTO public.items (name, qty) VALUES (NULL, 1)")
                .execute(&pool)
                .await
                .unwrap_err()
                .into();
        let check: RepositoryError =
            sqlx::query("INSERT INTO public.items (name, qty) VALUES ('a', 0)")
                .execute(&pool)
                .await
                .unwrap_err()
                .into();

        assert!(matches!(not_null, RepositoryError::Unexpected(_)));
        assert!(matches!(check, RepositoryError::Unexpected(_)));
    }

    #[sqlx::test(migrations = false)]
    async fn unexpected_keeps_the_sqlx_error_as_its_source(pool: PgPool) {
        let error: RepositoryError = sqlx::query("SELECT * FROM public.missing_table")
            .execute(&pool)
            .await
            .unwrap_err()
            .into();

        match error {
            RepositoryError::Unexpected(source) => {
                assert!(source.downcast_ref::<sqlx::Error>().is_some());
            }
            other => panic!("expected unexpected, got {other:?}"),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn other_errors_become_unexpected(pool: PgPool) {
        let error: RepositoryError = sqlx::query("SELECT * FROM public.missing_table")
            .execute(&pool)
            .await
            .unwrap_err()
            .into();

        assert!(matches!(error, RepositoryError::Unexpected(_)));
    }
}
