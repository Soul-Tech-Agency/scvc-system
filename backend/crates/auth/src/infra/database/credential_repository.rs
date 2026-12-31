use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::credential_repository::{
    CredentialCount, CredentialRepository, StaleBefore,
};

type Counts = (i64, i64, i64, i64, i64);

fn count_of(
    (sessions, login_codes, login_code_attempts, login_activity, login_notices): Counts,
) -> CredentialCount {
    CredentialCount {
        sessions,
        login_codes,
        login_code_attempts,
        login_activity,
        login_notices,
    }
}

pub struct PgCredentialRepository {
    pool: PgPool,
}

impl PgCredentialRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CredentialRepository for PgCredentialRepository {
    async fn count_of_user(&self, user_id: Uuid) -> Result<CredentialCount, RepositoryError> {
        let counts: Counts = sqlx::query_as(
            "SELECT (SELECT count(*) FROM auth.sessions WHERE user_id = $1),
                    (SELECT count(*) FROM auth.login_codes WHERE user_id = $1),
                    (SELECT count(*) FROM auth.login_code_attempts WHERE user_id = $1),
                    (SELECT count(*) FROM auth.login_activity WHERE user_id = $1),
                    (SELECT count(*) FROM auth.login_notices WHERE user_id = $1)",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(count_of(counts))
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        sqlx::query("DELETE FROM auth.sessions WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE auth.login_codes SET expires_at = LEAST(expires_at, created_at) WHERE user_id = $1",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM auth.login_code_attempts WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.login_activity WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.login_notices WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn count_stale(&self, before: &StaleBefore) -> Result<CredentialCount, RepositoryError> {
        let counts: Counts = sqlx::query_as(
            "SELECT (SELECT count(*) FROM auth.sessions
                     WHERE ended_at < $2 OR expires_at < $2),
                    (SELECT count(*) FROM auth.login_codes WHERE created_at < $1),
                    (SELECT count(*) FROM auth.login_code_attempts WHERE attempted_at < $3),
                    (SELECT count(*) FROM auth.login_activity WHERE occurred_at < $4),
                    (SELECT count(*) FROM auth.login_notices WHERE notified_at < $4)",
        )
        .bind(before.login_codes)
        .bind(before.sessions)
        .bind(before.login_code_attempts)
        .bind(before.login_activity)
        .fetch_one(&self.pool)
        .await?;

        Ok(count_of(counts))
    }

    async fn clean_up(
        &self,
        before: &StaleBefore,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM auth.sessions WHERE ended_at < $1 OR expires_at < $1")
            .bind(before.sessions)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.login_codes WHERE created_at < $1")
            .bind(before.login_codes)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.login_code_attempts WHERE attempted_at < $1")
            .bind(before.login_code_attempts)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.login_activity WHERE occurred_at < $1")
            .bind(before.login_activity)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth.login_notices WHERE notified_at < $1")
            .bind(before.login_activity)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use shared_kernel::Caller;

    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::traits::login_code_repository::{
        Attempt, Issue, LoginCodeRepository,
    };
    use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord, SEND_LIMITS};
    use crate::infra::database::login_code_repository::PgLoginCodeRepository;
    use crate::infra::database::testing::{migrate, outbox_types};

    fn action() -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "auth.credential.test",
            "user",
            Uuid::now_v7(),
        )
    }

    async fn insert_session(
        pool: &PgPool,
        user_id: Uuid,
        expires_in_days: i64,
        ended_days_ago: Option<i64>,
    ) {
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, token_hash, created_at, expires_at, ended_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(Uuid::now_v7().to_string())
        .bind(now - TimeDelta::days(90))
        .bind(now + TimeDelta::days(expires_in_days))
        .bind(ended_days_ago.map(|days| now - TimeDelta::days(days)))
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_code(pool: &PgPool, user_id: Uuid, created_hours_ago: i64) {
        let created_at = Utc::now() - TimeDelta::hours(created_hours_ago);
        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
             VALUES ($1, $2, 'login', 'email', 'ana@example.com', 'h', $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(created_at + TimeDelta::minutes(10))
        .bind(created_at)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_try(pool: &PgPool, user_id: Uuid, minutes_ago: i64) {
        sqlx::query(
            "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(Uuid::now_v7())
        .bind(Utc::now() - TimeDelta::minutes(minutes_ago))
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_login_activity(pool: &PgPool, user_id: Uuid, hours_ago: i64) {
        sqlx::query(
            "INSERT INTO auth.login_activity (id, kind, account_key, user_id, occurred_at)
             VALUES ($1, 'login_try', 'k', $2, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(Utc::now() - TimeDelta::hours(hours_ago))
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_login_notice(pool: &PgPool, user_id: Uuid, hours_ago: i64) {
        sqlx::query("INSERT INTO auth.login_notices (user_id, notified_at) VALUES ($1, $2)")
            .bind(user_id)
            .bind(Utc::now() - TimeDelta::hours(hours_ago))
            .execute(pool)
            .await
            .unwrap();
    }

    async fn users_left(pool: &PgPool) -> (Vec<Uuid>, Vec<Uuid>) {
        let activity = sqlx::query_scalar("SELECT user_id FROM auth.login_activity");
        let notices = sqlx::query_scalar("SELECT user_id FROM auth.login_notices");
        (
            activity.fetch_all(pool).await.unwrap(),
            notices.fetch_all(pool).await.unwrap(),
        )
    }

    async fn counts(pool: &PgPool) -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM auth.sessions), (SELECT count(*) FROM auth.login_codes)",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn tries(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.login_code_attempts")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn purges_the_sessions_and_tries_and_expires_the_codes_of_one_user_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCredentialRepository::new(pool.clone());
        let (user_id, stranger) = (Uuid::now_v7(), Uuid::now_v7());
        insert_session(&pool, user_id, 10, None).await;
        insert_session(&pool, stranger, 10, None).await;
        insert_code(&pool, user_id, 1).await;
        insert_try(&pool, user_id, 5).await;
        insert_try(&pool, user_id, 4).await;
        insert_try(&pool, stranger, 5).await;
        insert_login_activity(&pool, user_id, 1).await;
        insert_login_activity(&pool, user_id, 0).await;
        insert_login_activity(&pool, stranger, 1).await;
        insert_login_notice(&pool, user_id, 1).await;
        insert_login_notice(&pool, stranger, 1).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserPurged",
        };

        assert_eq!(
            repository.count_of_user(user_id).await.unwrap(),
            CredentialCount {
                sessions: 1,
                login_codes: 1,
                login_code_attempts: 2,
                login_activity: 2,
                login_notices: 1
            }
        );
        assert!(
            repository
                .purge_user(user_id, &action(), &entry)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .purge_user(user_id, &action(), &entry)
                .await
                .unwrap()
        );

        assert_eq!(counts(&pool).await, (1, 1));
        let expired: bool = sqlx::query_scalar(
            "SELECT bool_and(expires_at <= created_at) FROM auth.login_codes WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(expired);
        assert_eq!(tries(&pool).await, 1);
        assert_eq!(users_left(&pool).await, (vec![stranger], vec![stranger]));
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
    }

    #[sqlx::test(migrations = false)]
    async fn replacing_sign_ups_to_one_phone_never_sends_more_than_five_codes_an_hour(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let credentials = PgCredentialRepository::new(pool.clone());
        let codes = PgLoginCodeRepository::new(pool.clone());
        let now = Utc::now();
        let mut issued = 0;
        for minutes_ago in [55, 45, 35, 25, 15, 5] {
            let user_id = Uuid::now_v7();
            let code = LoginCode::new(
                user_id,
                LoginCodePurpose::SignUp,
                None,
                Channel::WhatsApp,
                "+5514999999999",
                "h".to_string(),
            )
            .unwrap()
            .requested_at(now - TimeDelta::minutes(minutes_ago));
            if codes
                .issue(&code, &SEND_LIMITS, &action(), &[], None)
                .await
                .unwrap()
                == Issue::Issued
            {
                issued += 1;
            }
            let entry = InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.UserPurged",
            };
            credentials
                .purge_user(user_id, &action(), &entry)
                .await
                .unwrap();
        }

        assert_eq!(issued, 5);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_users_code_is_refused_and_still_cleaned_up_after_24_hours(pool: PgPool) {
        migrate(&pool).await;
        let credentials = PgCredentialRepository::new(pool.clone());
        let codes = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let code = LoginCode::new(
            user_id,
            LoginCodePurpose::SignUp,
            None,
            Channel::WhatsApp,
            "+5514999999999",
            "h".to_string(),
        )
        .unwrap();
        codes
            .issue(&code, &SEND_LIMITS, &action(), &[], None)
            .await
            .unwrap();
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserPurged",
        };
        credentials
            .purge_user(user_id, &action(), &entry)
            .await
            .unwrap();
        let db_now: chrono::DateTime<Utc> = sqlx::query_scalar("SELECT now()")
            .fetch_one(&pool)
            .await
            .unwrap();
        let used = LoginCode::restore(LoginCodeRecord {
            id: code.id(),
            user_id,
            purpose: code.purpose(),
            purge_request_id: None,
            channel: code.channel(),
            destination: code.destination().to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: 0,
            expires_at: code.expires_at(),
            used_at: Some(db_now),
            created_at: code.created_at(),
        })
        .unwrap();

        let stored = codes
            .latest(user_id, &[LoginCodePurpose::SignUp])
            .await
            .unwrap();
        assert_eq!(stored.len(), 1);
        assert!(!stored[0].is_usable(db_now));
        assert!(matches!(
            codes.record_attempt(&code, &action()).await.unwrap(),
            Attempt::Refused
        ));
        assert!(!codes.confirm(&used, &action(), &[]).await.unwrap());
        let used_at: Option<chrono::DateTime<Utc>> =
            sqlx::query_scalar("SELECT used_at FROM auth.login_codes WHERE id = $1")
                .bind(code.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(used_at, None);

        let now = Utc::now();
        let before = StaleBefore {
            login_codes: now - TimeDelta::hours(24),
            login_code_attempts: now - TimeDelta::hours(24),
            sessions: now - TimeDelta::days(30),
            login_activity: now - TimeDelta::hours(24),
        };
        credentials.clean_up(&before, &action()).await.unwrap();
        assert_eq!(counts(&pool).await.1, 1);
        let a_day_later = StaleBefore {
            login_codes: code.created_at() + TimeDelta::seconds(1),
            ..before
        };
        credentials.clean_up(&a_day_later, &action()).await.unwrap();
        assert_eq!(counts(&pool).await.1, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn cleans_up_old_codes_and_tries_and_sessions_ended_or_expired_long_ago(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCredentialRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        insert_code(&pool, user_id, 25).await;
        insert_code(&pool, user_id, 23).await;
        insert_try(&pool, user_id, 24 * 60 + 1).await;
        insert_try(&pool, user_id, 24 * 60 - 1).await;
        insert_session(&pool, user_id, -31, None).await;
        insert_session(&pool, user_id, -29, None).await;
        insert_session(&pool, user_id, 10, Some(31)).await;
        insert_session(&pool, user_id, 10, Some(29)).await;
        insert_session(&pool, user_id, 10, None).await;
        let recent = Uuid::now_v7();
        insert_login_activity(&pool, user_id, 25).await;
        insert_login_activity(&pool, recent, 23).await;
        insert_login_notice(&pool, user_id, 25).await;
        insert_login_notice(&pool, recent, 23).await;
        let now = Utc::now();
        let before = StaleBefore {
            login_codes: now - TimeDelta::hours(24),
            login_code_attempts: now - TimeDelta::hours(24),
            sessions: now - TimeDelta::days(30),
            login_activity: now - TimeDelta::hours(24),
        };

        let stale = repository.count_stale(&before).await.unwrap();
        repository.clean_up(&before, &action()).await.unwrap();

        assert_eq!(
            stale,
            CredentialCount {
                sessions: 2,
                login_codes: 1,
                login_code_attempts: 1,
                login_activity: 1,
                login_notices: 1
            }
        );
        assert_eq!(counts(&pool).await, (3, 1));
        assert_eq!(tries(&pool).await, 1);
        assert_eq!(users_left(&pool).await, (vec![recent], vec![recent]));
        assert!(repository.count_stale(&before).await.unwrap().is_zero());
    }
}
