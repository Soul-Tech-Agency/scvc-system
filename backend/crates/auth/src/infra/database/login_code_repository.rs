use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::login_code_repository::{Issue, LoginCodeRepository};
use crate::enterprise::entities::login_code::{
    LoginCode, LoginCodeRecord, MAX_ATTEMPTS, SendLimit,
};

#[derive(sqlx::FromRow)]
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

impl LoginCodeRow {
    fn into_login_code(self) -> Result<LoginCode, RepositoryError> {
        LoginCode::restore(LoginCodeRecord {
            id: self.id,
            user_id: self.user_id,
            purpose: self.purpose.parse::<LoginCodePurpose>().map_err(corrupt)?,
            purge_request_id: self.purge_request_id,
            channel: self.channel.parse::<Channel>().map_err(corrupt)?,
            destination: self.destination,
            code_hash: self.code_hash,
            attempts: self.attempts,
            expires_at: self.expires_at,
            used_at: self.used_at,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgLoginCodeRepository {
    pool: PgPool,
}

impl PgLoginCodeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl LoginCodeRepository for PgLoginCodeRepository {
    async fn latest(
        &self,
        user_id: Uuid,
        purposes: &[LoginCodePurpose],
    ) -> Result<Vec<LoginCode>, RepositoryError> {
        let purposes: Vec<&str> = purposes.iter().map(LoginCodePurpose::as_str).collect();

        sqlx::query_as::<_, LoginCodeRow>(
            "SELECT DISTINCT ON (purpose)
                    id, user_id, purpose, purge_request_id, channel, destination, code_hash,
                    attempts, expires_at, used_at, created_at
             FROM auth.login_codes
             WHERE user_id = $1 AND purpose = ANY($2)
             ORDER BY purpose, created_at DESC, id DESC",
        )
        .bind(user_id)
        .bind(purposes)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(LoginCodeRow::into_login_code)
        .collect()
    }

    async fn latest_of_purge_request(
        &self,
        user_id: Uuid,
        purge_request_id: Uuid,
    ) -> Result<Option<LoginCode>, RepositoryError> {
        sqlx::query_as::<_, LoginCodeRow>(
            "SELECT id, user_id, purpose, purge_request_id, channel, destination, code_hash,
                    attempts, expires_at, used_at, created_at
             FROM auth.login_codes
             WHERE user_id = $1 AND purpose = $2 AND purge_request_id = $3
             ORDER BY created_at DESC, id DESC
             LIMIT 1",
        )
        .bind(user_id)
        .bind(LoginCodePurpose::CompanyPurge.as_str())
        .bind(purge_request_id)
        .fetch_optional(&self.pool)
        .await?
        .map(LoginCodeRow::into_login_code)
        .transpose()
    }

    async fn issue(
        &self,
        code: &LoginCode,
        limits: &[SendLimit],
        action: &ActionPerformed,
        events: &[EventEnvelope],
        entry: Option<&InboxEntry>,
    ) -> Result<Issue, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = entry
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(Issue::AlreadyProcessed);
        }

        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("auth.login_codes:{}", code.destination()))
            .execute(&mut *tx)
            .await?;
        for limit in limits {
            let sent: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM auth.login_codes
                 WHERE destination = $1 AND created_at > $2",
            )
            .bind(code.destination())
            .bind(code.created_at() - limit.window)
            .fetch_one(&mut *tx)
            .await?;
            if sent >= limit.max {
                tx.commit().await?;
                return Ok(Issue::Limited);
            }
        }

        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, purge_request_id, channel, destination, code_hash,
                attempts, expires_at, used_at, created_at)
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
        Ok(Issue::Issued)
    }

    async fn record_attempt(
        &self,
        code: &LoginCode,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let counted = sqlx::query(
            "UPDATE auth.login_codes SET attempts = attempts + 1
             WHERE id = $1 AND used_at IS NULL AND attempts < $2 AND expires_at > now()",
        )
        .bind(code.id())
        .bind(MAX_ATTEMPTS)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if counted {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(counted)
    }

    async fn confirm(
        &self,
        used_code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let Some(used_at) = used_code.used_at() else {
            return Ok(false);
        };
        let mut tx = self.pool.begin().await?;
        let used = sqlx::query(
            "UPDATE auth.login_codes SET used_at = $2
             WHERE id = $1 AND used_at IS NULL AND attempts <= $3 AND expires_at > $2",
        )
        .bind(used_code.id())
        .bind(used_at)
        .bind(MAX_ATTEMPTS)
        .execute(&mut *tx)
        .await?;
        if used.rows_affected() != 1 {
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

    use chrono::TimeDelta;
    use shared_kernel::Caller;
    use shared_kernel::events::LoginCodeRequested;

    use super::*;
    use crate::enterprise::entities::login_code::SEND_LIMITS;
    use crate::enterprise::value_objects::login_code::code::Code;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
    use crate::infra::database::testing::{migrate, outbox_types};

    fn secret() -> CodeSecret {
        CodeSecret::new(&[7; 32]).unwrap()
    }

    fn code_for(user_id: Uuid, purpose: LoginCodePurpose, destination: &str) -> LoginCode {
        LoginCode::new(
            user_id,
            purpose,
            None,
            Channel::Email,
            destination,
            secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap()
    }

    fn action(code: &LoginCode) -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "auth.login_code.test",
            "login_code",
            code.id(),
        )
    }

    fn event(code: &LoginCode) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: code.user_id(),
                purpose: code.purpose(),
                channel: code.channel(),
                destination: code.destination().to_string(),
                code: "123456".to_string(),
                expires_at: code.expires_at(),
            },
        )
    }

    async fn issue(repository: &PgLoginCodeRepository, code: &LoginCode) -> Issue {
        repository
            .issue(code, &SEND_LIMITS, &action(code), &[event(code)], None)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn issues_a_code_with_its_action_and_event(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");

        assert_eq!(issue(&repository, &code).await, Issue::Issued);

        let stored = repository
            .latest(code.user_id(), &[LoginCodePurpose::Login])
            .await
            .unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].id(), code.id());
        assert_eq!(stored[0].code_hash(), code.code_hash());
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "LoginCodeRequested"]
        );
        let sensitive: bool = sqlx::query_scalar(
            "SELECT sensitive FROM outbox.events WHERE event_type = 'LoginCodeRequested'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(sensitive);
    }

    #[sqlx::test(migrations = false)]
    async fn never_stores_the_code_itself(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        issue(&repository, &code).await;

        let row: String = sqlx::query_scalar("SELECT row_to_json(c)::text FROM auth.login_codes c")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert!(!row.contains("123456"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_code_within_a_minute_to_the_same_destination_is_limited(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        issue(
            &repository,
            &code_for(user_id, LoginCodePurpose::Login, "ana@example.com"),
        )
        .await;

        let second = code_for(user_id, LoginCodePurpose::Login, "ana@example.com");
        let other_destination = code_for(user_id, LoginCodePurpose::Login, "+5514999999999");

        assert_eq!(issue(&repository, &second).await, Issue::Limited);
        assert_eq!(issue(&repository, &other_destination).await, Issue::Issued);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 2);
    }

    async fn insert_sent(pool: &PgPool, destination: &str, seconds_ago: i64) {
        let created_at = Utc::now() - TimeDelta::seconds(seconds_ago);
        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
             VALUES ($1, $2, 'login', 'email', $3, 'h', $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(destination)
        .bind(created_at + TimeDelta::minutes(10))
        .bind(created_at)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_minute_limit_holds_inside_the_minute_and_is_over_after_it(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        insert_sent(&pool, "recent@example.com", 40).await;
        insert_sent(&pool, "older@example.com", 80).await;

        let recent = code_for(
            Uuid::now_v7(),
            LoginCodePurpose::Login,
            "recent@example.com",
        );
        let older = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "older@example.com");

        assert_eq!(issue(&repository, &recent).await, Issue::Limited);
        assert_eq!(issue(&repository, &older).await, Issue::Issued);
    }

    #[sqlx::test(migrations = false)]
    async fn the_hour_limit_is_five_codes_to_the_same_destination_from_anyone(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        for seconds in [120, 600, 1200, 1800, 3540] {
            insert_sent(&pool, "full@example.com", seconds).await;
        }
        for seconds in [120, 600, 1200, 1800, 3660] {
            insert_sent(&pool, "room@example.com", seconds).await;
        }

        let full = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "full@example.com");
        let room = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "room@example.com");

        assert_eq!(issue(&repository, &full).await, Issue::Limited);
        assert_eq!(issue(&repository, &room).await, Issue::Issued);
    }

    #[sqlx::test(migrations = false)]
    async fn a_limited_request_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        insert_sent(&pool, "ana@example.com", 5).await;
        let limited = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");

        assert_eq!(issue(&repository, &limited).await, Issue::Limited);

        assert!(outbox_types(&pool).await.is_empty());
        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(codes, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_requests_for_one_destination_issue_a_single_code(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));

        let tasks: Vec<_> = (0..8)
            .map(|_| {
                let repository = repository.clone();
                tokio::spawn(async move {
                    let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
                    issue(&repository, &code).await
                })
            })
            .collect();
        let mut outcomes = Vec::new();
        for task in tasks {
            outcomes.push(task.await.unwrap());
        }

        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| **outcome == Issue::Issued)
                .count(),
            1
        );
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| **outcome == Issue::Limited)
                .count(),
            7
        );
        let codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(codes, 1);
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "LoginCodeRequested"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_inbox_entry_is_recorded_once_even_when_limited(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let first = code_for(Uuid::now_v7(), LoginCodePurpose::SignUp, "ana@example.com");
        issue(&repository, &first).await;
        let limited = code_for(Uuid::now_v7(), LoginCodePurpose::SignUp, "ana@example.com");
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserRegistered",
        };

        let once = repository
            .issue(&limited, &SEND_LIMITS, &action(&limited), &[], Some(&entry))
            .await
            .unwrap();
        let twice = repository
            .issue(&limited, &SEND_LIMITS, &action(&limited), &[], Some(&entry))
            .await
            .unwrap();

        assert_eq!(once, Issue::Limited);
        assert_eq!(twice, Issue::AlreadyProcessed);
        let recorded: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(recorded, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn latest_returns_the_newest_code_of_each_purpose(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let old_login = code_for(user_id, LoginCodePurpose::Login, "a@example.com");
        let new_login = code_for(user_id, LoginCodePurpose::Login, "b@example.com");
        let sign_up = code_for(user_id, LoginCodePurpose::SignUp, "c@example.com");
        let contact_change = code_for(user_id, LoginCodePurpose::ContactChange, "d@example.com");
        for code in [&old_login, &new_login, &sign_up, &contact_change] {
            issue(&repository, code).await;
        }

        let latest = repository
            .latest(
                user_id,
                &[LoginCodePurpose::SignUp, LoginCodePurpose::Login],
            )
            .await
            .unwrap();

        let mut ids: Vec<Uuid> = latest.iter().map(LoginCode::id).collect();
        ids.sort();
        let mut expected = vec![new_login.id(), sign_up.id()];
        expected.sort();
        assert_eq!(ids, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn record_attempt_counts_up_to_the_maximum(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        issue(&repository, &code).await;

        for _ in 0..7 {
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap();
        }

        let stored = repository
            .latest(code.user_id(), &[LoginCodePurpose::Login])
            .await
            .unwrap();
        assert_eq!(stored[0].attempts(), MAX_ATTEMPTS);
        let actions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'auth.login_code.test'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(actions, 1 + i64::from(MAX_ATTEMPTS));
    }

    #[sqlx::test(migrations = false)]
    async fn parallel_tries_on_one_code_are_counted_at_most_five_times(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        issue(&repository, &code).await;

        let tasks: Vec<_> = (0..20)
            .map(|_| {
                let repository = repository.clone();
                let code = code.clone();
                tokio::spawn(async move {
                    repository
                        .record_attempt(&code, &action(&code))
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut counted = 0;
        for task in tasks {
            if task.await.unwrap() {
                counted += 1;
            }
        }

        assert_eq!(counted, MAX_ATTEMPTS);
        let stored = repository
            .latest(code.user_id(), &[LoginCodePurpose::Login])
            .await
            .unwrap();
        assert_eq!(stored[0].attempts(), MAX_ATTEMPTS);
    }

    #[sqlx::test(migrations = false)]
    async fn record_attempt_ignores_a_code_already_used_and_writes_no_action(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        issue(&repository, &code).await;
        sqlx::query("UPDATE auth.login_codes SET used_at = now() WHERE id = $1")
            .bind(code.id())
            .execute(&pool)
            .await
            .unwrap();
        let before = outbox_types(&pool).await;

        repository
            .record_attempt(&code, &action(&code))
            .await
            .unwrap();

        let attempts: i16 = sqlx::query_scalar("SELECT attempts FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(attempts, 0);
        assert_eq!(outbox_types(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn parallel_tries_are_counted_atomically_and_at_most_five_pass(pool: PgPool) {
        migrate(&pool).await;
        let repository = std::sync::Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        issue(&repository, &code).await;

        let tries: Vec<_> = (0..12)
            .map(|_| {
                let repository = repository.clone();
                let code = code.clone();
                tokio::spawn(async move {
                    repository
                        .record_attempt(&code, &action(&code))
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut counted = 0;
        for attempt in tries {
            if attempt.await.unwrap() {
                counted += 1;
            }
        }

        assert_eq!(counted, MAX_ATTEMPTS);
        let attempts: i16 = sqlx::query_scalar("SELECT attempts FROM auth.login_codes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(attempts, MAX_ATTEMPTS);
    }

    #[sqlx::test(migrations = false)]
    async fn an_expired_code_takes_no_try(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        issue(&repository, &code).await;
        sqlx::query("UPDATE auth.login_codes SET expires_at = now() - interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();

        assert!(
            !repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap()
        );
    }

    async fn accepted_purge_code(repository: &PgLoginCodeRepository) -> LoginCode {
        let mut code = LoginCode::new(
            Uuid::now_v7(),
            LoginCodePurpose::CompanyPurge,
            Some(Uuid::now_v7()),
            Channel::Email,
            &format!("{}@example.com", Uuid::now_v7()),
            secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap();
        issue(repository, &code).await;
        assert!(
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap()
        );
        let now = Utc::now();
        assert!(code.take_try(now));
        assert!(code.confirm(&secret(), "123456", now));
        code
    }

    fn purge_confirmed(code: &LoginCode) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::CompanyPurgeConfirmed {
                purge_request_id: code.purge_request_id().unwrap(),
                user_id: code.user_id(),
            },
        )
    }

    async fn used_at_of(pool: &PgPool, code: &LoginCode) -> Option<DateTime<Utc>> {
        sqlx::query_scalar("SELECT used_at FROM auth.login_codes WHERE id = $1")
            .bind(code.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn count_of(pool: &PgPool, event_type: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type = $1")
            .bind(event_type)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn confirming_uses_the_code_and_publishes_with_its_action_in_one_transaction(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = accepted_purge_code(&repository).await;
        let actions_before = count_of(&pool, "ActionPerformed").await;

        assert!(
            repository
                .confirm(&code, &action(&code), &[purge_confirmed(&code)])
                .await
                .unwrap()
        );

        assert_eq!(used_at_of(&pool, &code).await, code.used_at());
        assert_eq!(count_of(&pool, "CompanyPurgeConfirmed").await, 1);
        assert_eq!(count_of(&pool, "ActionPerformed").await, actions_before + 1);
        let payload: serde_json::Value = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events WHERE event_type = 'CompanyPurgeConfirmed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            payload,
            serde_json::json!({
                "purge_request_id": code.purge_request_id(),
                "user_id": code.user_id(),
            })
        );
    }

    #[sqlx::test(migrations = false)]
    async fn two_confirmations_at_once_use_the_code_and_publish_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let code = accepted_purge_code(&repository).await;

        let tasks: Vec<_> = (0..6)
            .map(|_| {
                let repository = repository.clone();
                let code = code.clone();
                tokio::spawn(async move {
                    repository
                        .confirm(&code, &action(&code), &[purge_confirmed(&code)])
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut confirmed = 0;
        for task in tasks {
            if task.await.unwrap() {
                confirmed += 1;
            }
        }

        assert_eq!(confirmed, 1);
        assert_eq!(count_of(&pool, "CompanyPurgeConfirmed").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_expired_code_confirms_nothing_and_publishes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = accepted_purge_code(&repository).await;
        sqlx::query("UPDATE auth.login_codes SET expires_at = now() - interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();
        let before = outbox_types(&pool).await;

        assert!(
            !repository
                .confirm(&code, &action(&code), &[purge_confirmed(&code)])
                .await
                .unwrap()
        );

        assert_eq!(used_at_of(&pool, &code).await, None);
        assert_eq!(outbox_types(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn a_code_not_confirmed_is_never_marked_used(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        issue(&repository, &code).await;
        let before = outbox_types(&pool).await;

        assert!(
            !repository
                .confirm(&code, &action(&code), &[])
                .await
                .unwrap()
        );

        assert_eq!(used_at_of(&pool, &code).await, None);
        assert_eq!(outbox_types(&pool).await, before);
    }

    fn purge_code_for(user_id: Uuid, purge_request_id: Uuid) -> LoginCode {
        LoginCode::new(
            user_id,
            LoginCodePurpose::CompanyPurge,
            Some(purge_request_id),
            Channel::Email,
            &format!("{}@example.com", Uuid::now_v7()),
            secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn latest_of_purge_request_returns_the_newest_code_of_that_user_and_request(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let older = purge_code_for(user_id, purge_request_id);
        let newer = purge_code_for(user_id, purge_request_id);
        let other_request = purge_code_for(user_id, Uuid::now_v7());
        let other_user = purge_code_for(Uuid::now_v7(), purge_request_id);
        let login = code_for(user_id, LoginCodePurpose::Login, "ana@example.com");
        for code in [&older, &newer, &other_request, &other_user, &login] {
            assert_eq!(issue(&repository, code).await, Issue::Issued);
        }

        let latest = repository
            .latest_of_purge_request(user_id, purge_request_id)
            .await
            .unwrap();
        let none = repository
            .latest_of_purge_request(user_id, Uuid::now_v7())
            .await
            .unwrap();

        assert_eq!(latest.map(|code| code.id()), Some(newer.id()));
        assert!(none.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn the_table_requires_a_purge_request_only_for_company_purge_codes(pool: PgPool) {
        migrate(&pool).await;

        let result = sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, purge_request_id, channel, destination, code_hash,
                attempts, expires_at, created_at)
             VALUES ($1, $2, 'company_purge', NULL, 'email', 'a@example.com', 'h', 0, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await;

        assert!(result.is_err());
    }
}
