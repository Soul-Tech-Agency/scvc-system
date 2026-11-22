use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::login_code_repository::{
    LoginCodeRepository, SendLimit,
};
use crate::enterprise::entities::login_code::{LoginCode, LoginCodeFields};

pub(crate) struct PgLoginCodeRepository {
    pool: PgPool,
}

impl PgLoginCodeRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct LoginCodeRow {
    id: Uuid,
    user_id: Uuid,
    purpose: String,
    purge_request_id: Option<Uuid>,
    channel: String,
    destination: String,
    code_hash: String,
    attempts: i16,
    expires_at: DateTime<Utc>,
    used_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl TryFrom<LoginCodeRow> for LoginCode {
    type Error = RepositoryError;

    fn try_from(row: LoginCodeRow) -> Result<Self, Self::Error> {
        LoginCode::restore(LoginCodeFields {
            id: row.id,
            user_id: row.user_id,
            purpose: LoginCodePurpose::from_str(&row.purpose).map_err(corrupt)?,
            purge_request_id: row.purge_request_id,
            channel: Channel::from_str(&row.channel).map_err(corrupt)?,
            destination: row.destination,
            code_hash: row.code_hash,
            attempts: row.attempts,
            expires_at: row.expires_at,
            used_at: row.used_at,
            created_at: row.created_at,
        })
        .map_err(corrupt)
    }
}

#[async_trait]
impl LoginCodeRepository for PgLoginCodeRepository {
    async fn count_since(
        &self,
        destination: &str,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM auth.login_codes WHERE destination = $1 AND created_at > $2",
        )
        .bind(destination)
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn find_latest(
        &self,
        user_id: Uuid,
        purpose: LoginCodePurpose,
    ) -> Result<Option<LoginCode>, RepositoryError> {
        sqlx::query_as::<_, LoginCodeRow>(
            "SELECT id, user_id, purpose, purge_request_id, channel, destination, code_hash, \
                    attempts, expires_at, used_at, created_at \
             FROM auth.login_codes \
             WHERE user_id = $1 AND purpose = $2 \
             ORDER BY created_at DESC, id DESC \
             LIMIT 1",
        )
        .bind(user_id)
        .bind(purpose.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(LoginCode::try_from)
        .transpose()
    }

    async fn register(
        &self,
        code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: Option<&InboxEntry>,
        limits: &[SendLimit],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(code.destination())
            .execute(&mut *tx)
            .await?;
        if let Some(entry) = inbox
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(false);
        }
        for limit in limits {
            let sent: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM auth.login_codes WHERE destination = $1 AND created_at > $2",
            )
            .bind(code.destination())
            .bind(limit.since)
            .fetch_one(&mut *tx)
            .await?;
            if sent >= limit.max {
                tx.commit().await?;
                return Ok(false);
            }
        }
        sqlx::query(
            "INSERT INTO auth.login_codes \
               (id, user_id, purpose, purge_request_id, channel, destination, code_hash, \
                attempts, expires_at, used_at, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(code.id())
        .bind(code.user_id())
        .bind(code.purpose().as_str())
        .bind(code.purge_request_id())
        .bind(code.channel().as_str())
        .bind(code.destination())
        .bind(code.code_hash())
        .bind(code.attempts())
        .bind(code.expires_at())
        .bind(code.used_at())
        .bind(code.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await
    }

    async fn add_attempt(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query(
            "UPDATE auth.login_codes SET attempts = attempts + 1 \
             WHERE id = $1 AND used_at IS NULL AND attempts < 5",
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() == 1)
    }

    async fn confirm(
        &self,
        id: Uuid,
        used_at: DateTime<Utc>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let used = sqlx::query(
            "UPDATE auth.login_codes SET used_at = $2 WHERE id = $1 AND used_at IS NULL",
        )
        .bind(id)
        .bind(used_at)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if used == 0 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Duration;
    use shared_kernel::Caller;
    use tokio::sync::Barrier;

    use super::*;
    use crate::infra::database::test_support::{create_outbox, outbox_types};

    fn code(user_id: Uuid, destination: &str, created_at: DateTime<Utc>) -> LoginCode {
        LoginCode::new(
            user_id,
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            destination.into(),
            "hash".into(),
            created_at,
        )
        .unwrap()
    }

    fn action(code: &LoginCode) -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "auth.login_code.register",
            "login_code",
            code.id(),
        )
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn registers_and_finds_the_latest_code(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let older = code(
            user_id,
            "ana@example.com",
            Utc::now() - Duration::minutes(2),
        );
        let newer = code(user_id, "ana@example.com", Utc::now());

        assert!(
            repository
                .register(&older, &action(&older), &[], None, &[])
                .await
                .unwrap()
        );
        assert!(
            repository
                .register(&newer, &action(&newer), &[], None, &[])
                .await
                .unwrap()
        );

        let found = repository
            .find_latest(user_id, LoginCodePurpose::Login)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.id(), newer.id());
        assert_eq!(found.destination(), "ana@example.com");
        assert!(
            repository
                .find_latest(user_id, LoginCodePurpose::SignUp)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            outbox_types(&pool).await,
            vec!["ActionPerformed", "ActionPerformed"]
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn register_with_a_recorded_inbox_writes_nothing(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserRegistered",
        };
        assert!(repository.record_inbox(&entry).await.unwrap());
        let code = code(Uuid::now_v7(), "ana@example.com", Utc::now());

        assert!(
            !repository
                .register(&code, &action(&code), &[], Some(&entry), &[])
                .await
                .unwrap()
        );
        assert!(
            repository
                .find_latest(code.user_id(), LoginCodePurpose::Login)
                .await
                .unwrap()
                .is_none()
        );
        assert!(!repository.record_inbox(&entry).await.unwrap());
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn counts_codes_per_destination_since_a_time(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool);
        let now = Utc::now();
        for (destination, minutes) in [
            ("a@example.com", 5),
            ("a@example.com", 50),
            ("b@example.com", 5),
        ] {
            let code = code(
                Uuid::now_v7(),
                destination,
                now - Duration::minutes(minutes),
            );
            repository
                .register(&code, &action(&code), &[], None, &[])
                .await
                .unwrap();
        }

        assert_eq!(
            repository
                .count_since("a@example.com", now - Duration::minutes(10))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            repository
                .count_since("a@example.com", now - Duration::hours(1))
                .await
                .unwrap(),
            2
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn concurrent_requests_respect_the_limits_per_destination(pool: PgPool) {
        create_outbox(&pool).await;
        let now = Utc::now();
        let limits = [
            SendLimit {
                since: now - Duration::minutes(1),
                max: 1,
            },
            SendLimit {
                since: now - Duration::hours(1),
                max: 5,
            },
        ];
        let mut warm = Vec::new();
        for _ in 0..5 {
            warm.push(pool.acquire().await.unwrap());
        }
        drop(warm);
        let start = Arc::new(Barrier::new(20));
        let tasks: Vec<_> = (0..20)
            .map(|_| {
                let repository = PgLoginCodeRepository::new(pool.clone());
                let start = start.clone();
                tokio::spawn(async move {
                    let code = code(Uuid::now_v7(), "ana@example.com", Utc::now());
                    start.wait().await;
                    repository
                        .register(&code, &action(&code), &[], None, &limits)
                        .await
                        .unwrap()
                })
            })
            .collect();

        let mut saved = 0;
        for task in tasks {
            if task.await.unwrap() {
                saved += 1;
            }
        }

        assert_eq!(saved, 1);
        assert_eq!(
            PgLoginCodeRepository::new(pool)
                .count_since("ana@example.com", now - Duration::hours(1))
                .await
                .unwrap(),
            1
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn a_request_over_the_limit_records_only_the_inbox_entry(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let now = Utc::now();
        let limits = [SendLimit {
            since: now - Duration::minutes(1),
            max: 1,
        }];
        let first = code(Uuid::now_v7(), "ana@example.com", now);
        assert!(
            repository
                .register(&first, &action(&first), &[], None, &limits)
                .await
                .unwrap()
        );
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserRegistered",
        };
        let second = code(Uuid::now_v7(), "ana@example.com", now);

        assert!(
            !repository
                .register(&second, &action(&second), &[], Some(&entry), &limits)
                .await
                .unwrap()
        );
        assert!(
            repository
                .find_latest(second.user_id(), LoginCodePurpose::Login)
                .await
                .unwrap()
                .is_none()
        );
        assert!(!repository.record_inbox(&entry).await.unwrap());
        assert_eq!(outbox_types(&pool).await, vec!["ActionPerformed"]);
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn add_attempt_stops_at_five(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool);
        let code = code(Uuid::now_v7(), "ana@example.com", Utc::now());
        repository
            .register(&code, &action(&code), &[], None, &[])
            .await
            .unwrap();

        for _ in 0..5 {
            assert!(repository.add_attempt(code.id()).await.unwrap());
        }

        assert!(!repository.add_attempt(code.id()).await.unwrap());
        let found = repository
            .find_latest(code.user_id(), LoginCodePurpose::Login)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.attempts(), 5);
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn the_hourly_limit_is_rechecked_inside_the_transaction(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let now = Utc::now();
        for minutes in [50, 40, 30, 20, 10] {
            let old = code(
                Uuid::now_v7(),
                "ana@example.com",
                now - Duration::minutes(minutes),
            );
            repository
                .register(&old, &action(&old), &[], None, &[])
                .await
                .unwrap();
        }
        let limits = [
            SendLimit {
                since: now - Duration::minutes(1),
                max: 1,
            },
            SendLimit {
                since: now - Duration::hours(1),
                max: 5,
            },
        ];
        let sixth = code(Uuid::now_v7(), "ana@example.com", now);

        assert!(
            !repository
                .register(&sixth, &action(&sixth), &[], None, &limits)
                .await
                .unwrap()
        );
        assert_eq!(
            repository
                .count_since("ana@example.com", now - Duration::hours(1))
                .await
                .unwrap(),
            5
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn the_limits_count_only_the_same_destination(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let now = Utc::now();
        let limits = [SendLimit {
            since: now - Duration::minutes(1),
            max: 1,
        }];
        let first = code(Uuid::now_v7(), "ana@example.com", now);
        repository
            .register(&first, &action(&first), &[], None, &limits)
            .await
            .unwrap();
        let other = code(Uuid::now_v7(), "bia@example.com", now);

        assert!(
            repository
                .register(&other, &action(&other), &[], None, &limits)
                .await
                .unwrap()
        );
    }

    fn user_purge_code(user_id: Uuid, purge_request_id: Uuid) -> LoginCode {
        LoginCode::new(
            user_id,
            LoginCodePurpose::UserPurge,
            Some(purge_request_id),
            Channel::Email,
            "ana@example.com".into(),
            "hash".into(),
            Utc::now(),
        )
        .unwrap()
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn stores_a_user_purge_code_with_its_request(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool);
        let purge_request_id = Uuid::now_v7();
        let code = user_purge_code(Uuid::now_v7(), purge_request_id);

        repository
            .register(&code, &action(&code), &[], None, &[])
            .await
            .unwrap();

        let found = repository
            .find_latest(code.user_id(), LoginCodePurpose::UserPurge)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.purge_request_id(), Some(purge_request_id));
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn the_table_rejects_a_user_purge_code_without_its_request(pool: PgPool) {
        let result = sqlx::query(
            "INSERT INTO auth.login_codes \
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at) \
             VALUES ($1, $2, 'user_purge', 'email', 'ana@example.com', 'hash', now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await;

        assert!(result.is_err());
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn confirm_uses_the_code_once_and_publishes_its_events(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let purge_request_id = Uuid::now_v7();
        let code = user_purge_code(user_id, purge_request_id);
        repository
            .register(&code, &action(&code), &[], None, &[])
            .await
            .unwrap();
        let event = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::UserPurgeConfirmed {
                purge_request_id,
                user_id,
            },
        );

        assert!(
            repository
                .confirm(
                    code.id(),
                    Utc::now(),
                    &action(&code),
                    std::slice::from_ref(&event)
                )
                .await
                .unwrap()
        );
        assert!(
            !repository
                .confirm(code.id(), Utc::now(), &action(&code), &[event])
                .await
                .unwrap()
        );

        let used = repository
            .find_latest(user_id, LoginCodePurpose::UserPurge)
            .await
            .unwrap()
            .unwrap();
        assert!(used.used_at().is_some());
        assert_eq!(
            outbox_types(&pool).await,
            vec!["ActionPerformed", "ActionPerformed", "UserPurgeConfirmed"]
        );
    }
}
