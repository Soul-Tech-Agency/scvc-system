pub mod idempotency;
pub mod inbox;
pub mod outbox;
pub mod period_lock;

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
            sqlx::Error::Database(database) if database.is_foreign_key_violation() => {
                RepositoryError::Conflict(
                    database
                        .constraint()
                        .unwrap_or("foreign_key_violation")
                        .to_string(),
                )
            }
            _ => RepositoryError::Unexpected(Box::new(error)),
        }
    }
}

pub const CONTENTION: &str = "contention";

const LOCK_NOT_AVAILABLE: &str = "55P03";
const DEADLOCK_DETECTED: &str = "40P01";
const SERIALIZATION_FAILURE: &str = "40001";
const QUERY_CANCELED: &str = "57014";

/// ADR 0031 D4: a lock not obtained in time, a deadlock, a serialization
/// failure or a statement canceled by its `statement_timeout` becomes
/// `RepositoryError::Conflict(CONTENTION)`; any other error is returned as it
/// is. Use it only on statements before a commit, where each of these means
/// the transaction is rolled back.
pub fn contention(error: RepositoryError) -> RepositoryError {
    let RepositoryError::Unexpected(source) = &error else {
        return error;
    };
    let code = source
        .downcast_ref::<sqlx::Error>()
        .and_then(|error| error.as_database_error())
        .and_then(|database| database.code().map(|code| code.into_owned()));
    match code.as_deref() {
        Some(LOCK_NOT_AVAILABLE | DEADLOCK_DETECTED | SERIALIZATION_FAILURE | QUERY_CANCELED) => {
            RepositoryError::Conflict(CONTENTION.to_string())
        }
        _ => error,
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
    async fn foreign_key_violation_becomes_conflict_with_the_constraint(pool: PgPool) {
        sqlx::raw_sql(
            "CREATE TABLE public.scales (id INT PRIMARY KEY);
             CREATE TABLE public.tickets (
               id       INT PRIMARY KEY,
               scale_id INT NOT NULL CONSTRAINT tickets_scale_id_fkey REFERENCES public.scales (id)
             );
             INSERT INTO public.scales (id) VALUES (1);
             INSERT INTO public.tickets (id, scale_id) VALUES (1, 1);",
        )
        .execute(&pool)
        .await
        .unwrap();

        let missing: RepositoryError =
            sqlx::query("INSERT INTO public.tickets (id, scale_id) VALUES (2, 9)")
                .execute(&pool)
                .await
                .unwrap_err()
                .into();
        let referenced: RepositoryError = sqlx::query("DELETE FROM public.scales WHERE id = 1")
            .execute(&pool)
            .await
            .unwrap_err()
            .into();

        assert!(
            matches!(missing, RepositoryError::Conflict(constraint) if constraint == "tickets_scale_id_fkey")
        );
        assert!(
            matches!(referenced, RepositoryError::Conflict(constraint) if constraint == "tickets_scale_id_fkey")
        );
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
