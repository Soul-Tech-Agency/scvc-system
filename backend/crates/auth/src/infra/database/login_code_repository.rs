use std::sync::atomic::{AtomicI64, Ordering};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::login_activity_repository::forget_try;
use super::{INBOX, corrupt};
use crate::application::repositories::traits::login_code_repository::{
    Attempt, Issue, LoginCodeRepository,
};
use crate::application::usecases::lockout_protection::LOCKOUT_PROTECTION_ACTIVE;
use crate::enterprise::entities::login_code::{
    FAILED_TRY_LIMIT, LimitScope, LoginCode, LoginCodeRecord, MAX_ATTEMPTS, SendLimit,
    capped_per_user,
};

static SIGN_UPS_BY_EMAIL_LOGGED: AtomicI64 = AtomicI64::new(0);
static SIGN_UPS_BY_WHATSAPP_LOGGED: AtomicI64 = AtomicI64::new(0);
static CONTACT_CHANGES_LOGGED: AtomicI64 = AtomicI64::new(0);

/// The last hour in which a sum of the whole system was logged as reached; `None` for a limit
/// of one destination or user, which is never logged.
fn logged_hour(scope: LimitScope, channel: Channel) -> Option<&'static AtomicI64> {
    match (scope, channel) {
        (LimitScope::Destination | LimitScope::User, _) => None,
        (LimitScope::SignUps, Channel::Email) => Some(&SIGN_UPS_BY_EMAIL_LOGGED),
        (LimitScope::SignUps, Channel::WhatsApp) => Some(&SIGN_UPS_BY_WHATSAPP_LOGGED),
        (LimitScope::ContactChanges, _) => Some(&CONTACT_CHANGES_LOGGED),
    }
}

/// Whether nothing was logged yet in the hour of `now`; `logged` keeps the last hour that was.
fn first_in_the_hour(logged: &AtomicI64, now: DateTime<Utc>) -> bool {
    let hour = now.timestamp() / 3600;
    logged.swap(hour, Ordering::Relaxed) != hour
}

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

pub(super) async fn forget_tries(
    conn: &mut PgConnection,
    used_code: &LoginCode,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM auth.login_code_attempts
         WHERE user_id = $1 AND login_code_id = $2",
    )
    .bind(used_code.user_id())
    .bind(used_code.id())
    .execute(&mut *conn)
    .await?;
    if let Some(counted_try) = used_code.counted_try() {
        forget_try(conn, counted_try).await?;
    }
    Ok(())
}

async fn failed_tries(
    conn: &mut PgConnection,
    user_id: Uuid,
    now: DateTime<Utc>,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM auth.login_code_attempts
         WHERE user_id = $1 AND attempted_at > $2",
    )
    .bind(user_id)
    .bind(now - FAILED_TRY_LIMIT.window)
    .fetch_one(conn)
    .await?)
}

async fn count_sent(
    conn: &mut PgConnection,
    code: &LoginCode,
    scope: LimitScope,
    capped: &[LoginCodePurpose],
    since: DateTime<Utc>,
) -> Result<i64, RepositoryError> {
    let count = match scope {
        LimitScope::Destination => {
            sqlx::query_scalar(
                "SELECT count(*) FROM auth.login_codes
                 WHERE destination = $1 AND created_at > $2",
            )
            .bind(code.destination())
            .bind(since)
            .fetch_one(conn)
            .await?
        }
        LimitScope::User if !capped.contains(&code.purpose()) => 0,
        LimitScope::User => sent_to_user(conn, code.user_id(), capped, since).await?,
        LimitScope::SignUps if code.purpose() != LoginCodePurpose::SignUp => 0,
        LimitScope::ContactChanges if code.purpose() != LoginCodePurpose::ContactChange => 0,
        LimitScope::SignUps => {
            sent_in_the_system(conn, code.purpose(), Some(code.channel()), since).await?
        }
        LimitScope::ContactChanges => sent_in_the_system(conn, code.purpose(), None, since).await?,
    };
    Ok(count)
}

async fn sent_in_the_system(
    conn: &mut PgConnection,
    purpose: LoginCodePurpose,
    channel: Option<Channel>,
    since: DateTime<Utc>,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM auth.login_codes
         WHERE purpose = $1 AND ($2::text IS NULL OR channel = $2) AND created_at > $3",
    )
    .bind(purpose.as_str())
    .bind(channel.map(|channel| channel.as_str()))
    .bind(since)
    .fetch_one(conn)
    .await?)
}

async fn sent_to_user(
    conn: &mut PgConnection,
    user_id: Uuid,
    purposes: &[LoginCodePurpose],
    since: DateTime<Utc>,
) -> Result<i64, RepositoryError> {
    let purposes: Vec<&str> = purposes.iter().map(LoginCodePurpose::as_str).collect();
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM auth.login_codes
         WHERE user_id = $1 AND purpose = ANY($2) AND created_at > $3",
    )
    .bind(user_id)
    .bind(purposes)
    .bind(since)
    .fetch_one(conn)
    .await?)
}

pub struct PgLoginCodeRepository {
    pool: PgPool,
    lockout_protection: bool,
}

impl PgLoginCodeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            lockout_protection: LOCKOUT_PROTECTION_ACTIVE,
        }
    }

    pub fn with_lockout_protection(mut self, active: bool) -> Self {
        self.lockout_protection = active;
        self
    }

    async fn at_the_failed_try_cap(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        Ok(!self.lockout_protection
            && failed_tries(conn, user_id, now).await? >= FAILED_TRY_LIMIT.max)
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
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("auth.login_codes.user:{}", code.user_id()))
            .execute(&mut *tx)
            .await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("auth.login_code_attempts:{}", code.user_id()))
            .execute(&mut *tx)
            .await?;
        if self
            .at_the_failed_try_cap(&mut tx, code.user_id(), Utc::now())
            .await?
        {
            tx.commit().await?;
            return Ok(Issue::Limited);
        }
        let sum = match code.purpose() {
            LoginCodePurpose::SignUp => Some("auth.login_codes.sign_ups"),
            LoginCodePurpose::ContactChange => Some("auth.login_codes.contact_changes"),
            LoginCodePurpose::Login | LoginCodePurpose::CompanyPurge => None,
        };
        if let Some(sum) = sum {
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(sum)
                .execute(&mut *tx)
                .await?;
        }
        let capped = capped_per_user(self.lockout_protection);
        for limit in limits {
            let since = code.created_at() - limit.window;
            let sent = count_sent(&mut tx, code, limit.scope, capped, since).await?;
            if sent >= limit.max {
                if let Some(logged) = logged_hour(limit.scope, code.channel())
                    && first_in_the_hour(logged, Utc::now())
                {
                    tracing::error!(
                        purpose = code.purpose().as_str(),
                        channel = code.channel().as_str(),
                        max = limit.max,
                        "the codes reached the limit of the whole system"
                    );
                }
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
    ) -> Result<Attempt, RepositoryError> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("auth.login_code_attempts:{}", code.user_id()))
            .execute(&mut *tx)
            .await?;
        if self
            .at_the_failed_try_cap(&mut tx, code.user_id(), now)
            .await?
        {
            return Ok(Attempt::Capped);
        }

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
        if !counted {
            return Ok(Attempt::Refused);
        }

        sqlx::query(
            "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(code.user_id())
        .bind(code.id())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Attempt::Counted)
    }

    async fn capped(&self, user_id: Uuid, limits: &[SendLimit]) -> Result<bool, RepositoryError> {
        let now = Utc::now();
        let mut conn = self.pool.acquire().await?;
        if self.at_the_failed_try_cap(&mut conn, user_id, now).await? {
            return Ok(true);
        }
        let capped = capped_per_user(self.lockout_protection);
        for limit in limits
            .iter()
            .filter(|limit| limit.scope == LimitScope::User)
        {
            let since = now - limit.window;
            if sent_to_user(&mut conn, user_id, capped, since).await? >= limit.max {
                return Ok(true);
            }
        }
        Ok(false)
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

        forget_tries(&mut tx, used_code).await?;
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
    use crate::application::repositories::traits::login_activity_repository::LoginActivityRepository;
    use crate::enterprise::entities::login_activity::LoginActivity;
    use crate::enterprise::entities::login_code::SEND_LIMITS;
    use crate::enterprise::value_objects::login_code::code::Code;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
    use crate::infra::database::login_activity_repository::PgLoginActivityRepository;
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
        let created_at = shared_kernel::now() - TimeDelta::seconds(seconds_ago);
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

    async fn insert_codes(pool: &PgPool, purpose: LoginCodePurpose, count: i32, minutes_ago: i32) {
        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
             SELECT gen_random_uuid(), gen_random_uuid(), $1, 'email',
                    gen_random_uuid()::text || '@example.com', 'h',
                    now() - make_interval(mins => $3 - 10), now() - make_interval(mins => $3)
             FROM generate_series(1, $2)",
        )
        .bind(purpose.as_str())
        .bind(count)
        .bind(minutes_ago)
        .execute(pool)
        .await
        .unwrap();
    }

    fn sign_up_code(destination: &str) -> LoginCode {
        code_for(Uuid::now_v7(), LoginCodePurpose::SignUp, destination)
    }

    #[sqlx::test(migrations = false)]
    async fn the_101st_sign_up_code_in_an_hour_is_limited_and_a_login_code_is_not(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        insert_codes(&pool, LoginCodePurpose::SignUp, 99, 30).await;
        insert_codes(&pool, LoginCodePurpose::SignUp, 5, 61).await;
        insert_codes(&pool, LoginCodePurpose::Login, 100, 30).await;

        let last = issue(&repository, &sign_up_code("bia@example.com")).await;
        let next = issue(&repository, &sign_up_code("caio@example.com")).await;
        let login = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");

        assert_eq!(last, Issue::Issued);
        assert_eq!(next, Issue::Limited);
        assert_eq!(issue(&repository, &login).await, Issue::Issued);
    }

    #[sqlx::test(migrations = false)]
    async fn the_301st_sign_up_code_in_a_day_is_limited(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        insert_codes(&pool, LoginCodePurpose::SignUp, 299, 120).await;
        insert_codes(&pool, LoginCodePurpose::SignUp, 5, 24 * 60 + 1).await;

        let last = issue(&repository, &sign_up_code("bia@example.com")).await;
        let next = issue(&repository, &sign_up_code("caio@example.com")).await;

        assert_eq!(last, Issue::Issued);
        assert_eq!(next, Issue::Limited);
    }

    fn code_by_whatsapp(purpose: LoginCodePurpose, destination: &str) -> LoginCode {
        LoginCode::new(
            Uuid::now_v7(),
            purpose,
            None,
            Channel::WhatsApp,
            destination,
            secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_sign_up_codes_by_email_at_their_limit_leave_the_ones_by_whatsapp_open(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        insert_codes(&pool, LoginCodePurpose::SignUp, 100, 30).await;

        let by_email = issue(&repository, &sign_up_code("bia@example.com")).await;
        let by_whatsapp = issue(
            &repository,
            &code_by_whatsapp(LoginCodePurpose::SignUp, "+5514988888888"),
        )
        .await;

        assert_eq!(by_email, Issue::Limited);
        assert_eq!(by_whatsapp, Issue::Issued);
    }

    #[sqlx::test(migrations = false)]
    async fn the_101st_contact_change_code_in_24_hours_is_limited_on_any_channel(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        insert_codes(&pool, LoginCodePurpose::ContactChange, 99, 23 * 60).await;
        insert_codes(&pool, LoginCodePurpose::ContactChange, 5, 24 * 60 + 1).await;
        insert_codes(&pool, LoginCodePurpose::SignUp, 99, 30).await;

        let last = issue(
            &repository,
            &code_by_whatsapp(LoginCodePurpose::ContactChange, "+5514988888888"),
        )
        .await;
        let next = code_for(
            Uuid::now_v7(),
            LoginCodePurpose::ContactChange,
            "caio@example.com",
        );

        assert_eq!(last, Issue::Issued);
        assert_eq!(issue(&repository, &next).await, Issue::Limited);
        assert_eq!(
            issue(&repository, &sign_up_code("bia@example.com")).await,
            Issue::Issued
        );
    }

    async fn issued_at_once(pool: &PgPool, purpose: LoginCodePurpose) -> usize {
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let tasks: Vec<_> = (0..8)
            .map(|number| {
                let repository = repository.clone();
                tokio::spawn(async move {
                    let destination = format!("{}{number}@example.com", purpose.as_str());
                    let code = code_for(Uuid::now_v7(), purpose, &destination);
                    issue(&repository, &code).await
                })
            })
            .collect();
        let mut issued = 0;
        for task in tasks {
            if task.await.unwrap() == Issue::Issued {
                issued += 1;
            }
        }
        issued
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_codes_never_pass_the_limit_of_the_whole_system(pool: PgPool) {
        migrate(&pool).await;
        for purpose in [LoginCodePurpose::SignUp, LoginCodePurpose::ContactChange] {
            insert_codes(&pool, purpose, 99, 30).await;

            assert_eq!(issued_at_once(&pool, purpose).await, 1, "{purpose:?}");
        }
    }

    #[test]
    fn each_sum_of_the_whole_system_has_its_own_mark_in_the_log() {
        let marks = [
            logged_hour(LimitScope::SignUps, Channel::Email).unwrap(),
            logged_hour(LimitScope::SignUps, Channel::WhatsApp).unwrap(),
            logged_hour(LimitScope::ContactChanges, Channel::Email).unwrap(),
        ];

        for (index, mark) in marks.iter().enumerate() {
            for other in &marks[index + 1..] {
                assert!(!std::ptr::eq(*mark, *other));
            }
        }
        assert!(std::ptr::eq(
            marks[2],
            logged_hour(LimitScope::ContactChanges, Channel::WhatsApp).unwrap()
        ));
        assert!(logged_hour(LimitScope::User, Channel::Email).is_none());
    }

    #[test]
    fn a_reached_sum_is_logged_once_in_each_hour() {
        let logged = AtomicI64::new(0);
        let at = |time: &str| time.parse::<DateTime<Utc>>().unwrap();

        assert!(first_in_the_hour(&logged, at("2026-12-31T10:05:00Z")));
        assert!(!first_in_the_hour(&logged, at("2026-12-31T10:59:59Z")));
        assert!(first_in_the_hour(&logged, at("2026-12-31T11:00:00Z")));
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
            if task.await.unwrap() == Attempt::Counted {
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
            if attempt.await.unwrap() == Attempt::Counted {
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

        assert_eq!(
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap(),
            Attempt::Refused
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
        assert_eq!(
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap(),
            Attempt::Counted
        );
        let now = shared_kernel::now();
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
    async fn confirming_forgets_the_try_that_was_counted_for_it_and_no_other(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let activity = PgLoginActivityRepository::new(pool.clone());
        let code = accepted_purge_code(&repository).await;
        let now = shared_kernel::now();
        let counted = LoginActivity::confirmation_try(&secret(), code.user_id(), None, now);
        let wrong = LoginActivity::confirmation_try(&secret(), code.user_id(), None, now);
        for tried in [&counted, &wrong] {
            activity.record_try(tried).await.unwrap();
        }
        let code = code.tried_by(Some(counted));

        assert!(
            repository
                .confirm(&code, &action(&code), &[])
                .await
                .unwrap()
        );

        let left: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM auth.login_activity")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(left, [wrong.id()]);
    }

    fn off_and_on(pool: &PgPool) -> (PgLoginCodeRepository, PgLoginCodeRepository) {
        let with =
            |active| PgLoginCodeRepository::new(pool.clone()).with_lockout_protection(active);
        (with(false), with(true))
    }

    async fn insert_sent_to(pool: &PgPool, user_id: Uuid, purpose: LoginCodePurpose, count: i32) {
        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
             SELECT gen_random_uuid(), $1, $2, 'email', 'p' || number || '@example.com', 'h',
                    now() - interval '1 hour', now() - interval '2 hours'
             FROM generate_series(1, $3) AS number",
        )
        .bind(user_id)
        .bind(purpose.as_str())
        .bind(count)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn with_the_protection_on_only_what_a_signed_in_person_asks_for_counts_for_the_user(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (off, on) = off_and_on(&pool);
        let user_id = Uuid::now_v7();
        let change = |number: i32| {
            let destination = format!("nova{number}@example.com");
            code_for(user_id, LoginCodePurpose::ContactChange, &destination)
        };
        insert_sent_to(&pool, user_id, LoginCodePurpose::Login, 20).await;

        assert_eq!(issue(&off, &change(1)).await, Issue::Limited);
        assert!(off.capped(user_id, &SEND_LIMITS).await.unwrap());
        assert_eq!(issue(&on, &change(1)).await, Issue::Issued);
        assert!(!on.capped(user_id, &SEND_LIMITS).await.unwrap());

        insert_sent_to(&pool, user_id, LoginCodePurpose::ContactChange, 19).await;
        let login = code_for(user_id, LoginCodePurpose::Login, "ana@example.com");

        assert_eq!(issue(&on, &change(2)).await, Issue::Limited);
        assert!(on.capped(user_id, &SEND_LIMITS).await.unwrap());
        assert_eq!(issue(&on, &login).await, Issue::Issued);
    }

    #[sqlx::test(migrations = false)]
    async fn with_the_protection_on_twenty_wrong_tries_hold_nothing_of_the_user_back(pool: PgPool) {
        migrate(&pool).await;
        let (off, on) = off_and_on(&pool);
        let code = code_for(Uuid::now_v7(), LoginCodePurpose::Login, "ana@example.com");
        assert_eq!(issue(&off, &code).await, Issue::Issued);
        sqlx::query(
            "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at)
             SELECT gen_random_uuid(), $1, gen_random_uuid(), now() FROM generate_series(1, 20)",
        )
        .bind(code.user_id())
        .execute(&pool)
        .await
        .unwrap();
        let next = code_for(code.user_id(), LoginCodePurpose::Login, "outra@example.com");

        for (repository, attempt, issued, capped) in [
            (&off, Attempt::Capped, Issue::Limited, true),
            (&on, Attempt::Counted, Issue::Issued, false),
        ] {
            assert_eq!(
                repository
                    .record_attempt(&code, &action(&code))
                    .await
                    .unwrap(),
                attempt
            );
            assert_eq!(issue(repository, &next).await, issued);
            assert_eq!(
                repository
                    .capped(code.user_id(), &SEND_LIMITS)
                    .await
                    .unwrap(),
                capped
            );
        }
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

    async fn insert_sent_to_user(pool: &PgPool, user_id: Uuid, seconds_ago: i64) {
        let created_at = shared_kernel::now() - TimeDelta::seconds(seconds_ago);
        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
             VALUES ($1, $2, 'login', 'email', $3, 'h', $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(format!("{}@example.com", Uuid::now_v7()))
        .bind(created_at + TimeDelta::minutes(10))
        .bind(created_at)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_try(pool: &PgPool, user_id: Uuid, seconds_ago: i64) {
        sqlx::query(
            "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(Uuid::now_v7())
        .bind(shared_kernel::now() - TimeDelta::seconds(seconds_ago))
        .execute(pool)
        .await
        .unwrap();
    }

    async fn tries_of(pool: &PgPool, user_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.login_code_attempts WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn attempts_of(pool: &PgPool, code: &LoginCode) -> i16 {
        sqlx::query_scalar("SELECT attempts FROM auth.login_codes WHERE id = $1")
            .bind(code.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    fn unique_code_for(user_id: Uuid) -> LoginCode {
        code_for(
            user_id,
            LoginCodePurpose::Login,
            &format!("{}@example.com", Uuid::now_v7()),
        )
    }

    #[sqlx::test(migrations = false)]
    async fn the_user_limit_is_twenty_codes_in_24_hours_across_destinations(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let (full, room) = (Uuid::now_v7(), Uuid::now_v7());
        for hour in 1..=20 {
            insert_sent_to_user(&pool, full, hour * 3600 - 60).await;
        }
        for hour in 1..=19 {
            insert_sent_to_user(&pool, room, hour * 3600 - 60).await;
        }
        insert_sent_to_user(&pool, room, 24 * 3600 + 60).await;

        assert_eq!(
            issue(&repository, &unique_code_for(full)).await,
            Issue::Limited
        );
        assert_eq!(
            issue(&repository, &unique_code_for(room)).await,
            Issue::Issued
        );
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_requests_for_one_user_never_pass_the_daily_limit(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let user_id = Uuid::now_v7();
        for hour in 1..=19 {
            insert_sent_to_user(&pool, user_id, hour * 3600).await;
        }

        let tasks: Vec<_> = (0..8)
            .map(|_| {
                let repository = repository.clone();
                tokio::spawn(async move { issue(&repository, &unique_code_for(user_id)).await })
            })
            .collect();
        let mut issued = 0;
        for task in tasks {
            if task.await.unwrap() == Issue::Issued {
                issued += 1;
            }
        }

        assert_eq!(issued, 1);
        let codes: i64 =
            sqlx::query_scalar("SELECT count(*) FROM auth.login_codes WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(codes, 20);
    }

    #[sqlx::test(migrations = false)]
    async fn the_21st_try_of_a_user_in_24_hours_is_capped_and_not_counted_on_the_code(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let code = unique_code_for(user_id);
        issue(&repository, &code).await;
        for minutes in 1..=20 {
            insert_try(&pool, user_id, minutes * 60).await;
        }
        let before = outbox_types(&pool).await;

        assert_eq!(
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap(),
            Attempt::Capped
        );

        assert_eq!(attempts_of(&pool, &code).await, 0);
        assert_eq!(tries_of(&pool, user_id).await, 20);
        assert_eq!(outbox_types(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn a_try_older_than_24_hours_no_longer_counts_towards_the_cap(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        for minutes in 1..=19 {
            insert_try(&pool, user_id, minutes * 60).await;
        }
        insert_try(&pool, user_id, 24 * 3600 + 1).await;
        let code = unique_code_for(user_id);
        issue(&repository, &code).await;

        assert_eq!(
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap(),
            Attempt::Counted
        );

        assert_eq!(attempts_of(&pool, &code).await, 1);
        assert_eq!(tries_of(&pool, user_id).await, 21);
    }

    #[sqlx::test(migrations = false)]
    async fn the_tries_of_other_users_do_not_count_towards_the_cap(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let stranger = Uuid::now_v7();
        for minutes in 1..=20 {
            insert_try(&pool, stranger, minutes * 60).await;
        }
        let code = unique_code_for(Uuid::now_v7());
        issue(&repository, &code).await;

        assert_eq!(
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap(),
            Attempt::Counted
        );
    }

    #[sqlx::test(migrations = false)]
    async fn parallel_tries_across_codes_of_one_user_never_pass_the_cap(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let user_id = Uuid::now_v7();
        for minutes in 1..=17 {
            insert_try(&pool, user_id, minutes * 60).await;
        }
        let codes = [unique_code_for(user_id), unique_code_for(user_id)];
        for code in &codes {
            issue(&repository, code).await;
        }

        let tasks: Vec<_> = (0..12)
            .map(|index| {
                let repository = repository.clone();
                let code = codes[index % 2].clone();
                tokio::spawn(async move {
                    repository
                        .record_attempt(&code, &action(&code))
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut outcomes = Vec::new();
        for task in tasks {
            outcomes.push(task.await.unwrap());
        }

        let counted = outcomes
            .iter()
            .filter(|outcome| **outcome == Attempt::Counted)
            .count();
        assert_eq!(counted, 3);
        assert!(
            outcomes
                .iter()
                .all(|outcome| matches!(outcome, Attempt::Counted | Attempt::Capped))
        );
        assert_eq!(tries_of(&pool, user_id).await, 20);
        assert_eq!(
            attempts_of(&pool, &codes[0]).await + attempts_of(&pool, &codes[1]).await,
            3
        );
    }

    #[sqlx::test(migrations = false)]
    async fn parallel_right_submissions_of_one_code_leave_no_try(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let code = purge_code_for(Uuid::now_v7(), Uuid::now_v7());
        issue(&repository, &code).await;

        let tasks: Vec<_> = (0..4)
            .map(|_| {
                let repository = repository.clone();
                let mut submitted = code.clone();
                tokio::spawn(async move {
                    if repository
                        .record_attempt(&submitted, &action(&submitted))
                        .await
                        .unwrap()
                        != Attempt::Counted
                    {
                        return false;
                    }
                    let now = shared_kernel::now();
                    assert!(submitted.take_try(now));
                    assert!(submitted.confirm(&secret(), "123456", now));
                    repository
                        .confirm(
                            &submitted,
                            &action(&submitted),
                            &[purge_confirmed(&submitted)],
                        )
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
        assert_eq!(tries_of(&pool, code.user_id()).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_user_at_the_failed_try_cap_is_sent_no_code(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let (capped, below) = (Uuid::now_v7(), Uuid::now_v7());
        for minutes in 1..=20 {
            insert_try(&pool, capped, minutes * 60).await;
        }
        for minutes in 1..=19 {
            insert_try(&pool, below, minutes * 60).await;
        }
        insert_try(&pool, below, 24 * 3600 + 1).await;

        assert_eq!(
            issue(&repository, &unique_code_for(capped)).await,
            Issue::Limited
        );
        assert_eq!(
            issue(&repository, &unique_code_for(below)).await,
            Issue::Issued
        );
        let codes: i64 =
            sqlx::query_scalar("SELECT count(*) FROM auth.login_codes WHERE user_id = $1")
                .bind(capped)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(codes, 0);
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "LoginCodeRequested"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn capped_once_the_user_reached_the_failed_try_cap_or_the_send_cap(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let (tried, sent, below, old) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        for minutes in 1..=20 {
            insert_try(&pool, tried, minutes * 60).await;
            insert_sent_to_user(&pool, sent, minutes * 3600 - 60).await;
            insert_try(&pool, old, 24 * 3600 + minutes).await;
            insert_sent_to_user(&pool, old, 24 * 3600 + minutes).await;
        }
        for minutes in 1..=19 {
            insert_try(&pool, below, minutes * 60).await;
            insert_sent_to_user(&pool, below, minutes * 3600).await;
        }

        let capped = |user_id| {
            let repository = &repository;
            async move { repository.capped(user_id, &SEND_LIMITS).await.unwrap() }
        };
        assert!(capped(tried).await);
        assert!(capped(sent).await);
        assert!(!capped(below).await);
        assert!(!capped(old).await);
    }

    async fn insert_try_of_code(pool: &PgPool, user_id: Uuid, code_id: Uuid, seconds_ago: i64) {
        sqlx::query(
            "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(code_id)
        .bind(shared_kernel::now() - TimeDelta::seconds(seconds_ago))
        .execute(pool)
        .await
        .unwrap();
    }

    async fn try_ages_of(pool: &PgPool, code_id: Uuid) -> Vec<i64> {
        let times: Vec<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT attempted_at FROM auth.login_code_attempts
             WHERE login_code_id = $1 ORDER BY attempted_at",
        )
        .bind(code_id)
        .fetch_all(pool)
        .await
        .unwrap();
        times
            .into_iter()
            .map(|time| (shared_kernel::now() - time).num_seconds())
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn a_counted_try_is_recorded_for_the_user_the_code_and_the_moment(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let code = unique_code_for(Uuid::now_v7());
        issue(&repository, &code).await;
        let before = shared_kernel::now();

        assert_eq!(
            repository
                .record_attempt(&code, &action(&code))
                .await
                .unwrap(),
            Attempt::Counted
        );

        let (user_id, code_id, at): (Uuid, Uuid, DateTime<Utc>) = sqlx::query_as(
            "SELECT user_id, login_code_id, attempted_at FROM auth.login_code_attempts",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((user_id, code_id), (code.user_id(), code.id()));
        assert!(at >= before - TimeDelta::seconds(1) && at <= shared_kernel::now());
    }

    #[sqlx::test(migrations = false)]
    async fn a_refused_try_records_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let expired = unique_code_for(user_id);
        let used = unique_code_for(user_id);
        let exhausted = unique_code_for(user_id);
        for code in [&expired, &used, &exhausted] {
            issue(&repository, code).await;
        }
        sqlx::query(
            "UPDATE auth.login_codes SET expires_at = now() - interval '1 second' WHERE id = $1",
        )
        .bind(expired.id())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE auth.login_codes SET used_at = now() WHERE id = $1")
            .bind(used.id())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE auth.login_codes SET attempts = 5 WHERE id = $1")
            .bind(exhausted.id())
            .execute(&pool)
            .await
            .unwrap();
        let before = outbox_types(&pool).await;

        for code in [&expired, &used, &exhausted] {
            assert_eq!(
                repository
                    .record_attempt(code, &action(code))
                    .await
                    .unwrap(),
                Attempt::Refused
            );
        }

        assert_eq!(tries_of(&pool, user_id).await, 0);
        assert_eq!(outbox_types(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn parallel_tries_on_one_code_leave_exactly_five_tries_recorded(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let code = unique_code_for(Uuid::now_v7());
        issue(&repository, &code).await;

        let tasks: Vec<_> = (0..16)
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
        for task in tasks {
            task.await.unwrap();
        }

        assert_eq!(tries_of(&pool, code.user_id()).await, 5);
        assert_eq!(attempts_of(&pool, &code).await, 5);
    }

    #[sqlx::test(migrations = false)]
    async fn only_one_of_many_parallel_tries_takes_the_last_slot_under_the_cap(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let user_id = Uuid::now_v7();
        for minutes in 1..=19 {
            insert_try(&pool, user_id, minutes * 60).await;
        }
        let codes: Vec<LoginCode> = (0..8).map(|_| unique_code_for(user_id)).collect();
        for code in &codes {
            issue(&repository, code).await;
        }

        let tasks: Vec<_> = codes
            .iter()
            .cloned()
            .map(|code| {
                let repository = repository.clone();
                tokio::spawn(async move {
                    repository
                        .record_attempt(&code, &action(&code))
                        .await
                        .unwrap()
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
                .filter(|outcome| **outcome == Attempt::Counted)
                .count(),
            1
        );
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| **outcome == Attempt::Capped)
                .count(),
            7
        );
        assert_eq!(tries_of(&pool, user_id).await, 20);
        let mut attempts = 0;
        for code in &codes {
            attempts += attempts_of(&pool, code).await;
        }
        assert_eq!(attempts, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_oldest_try_inside_24_hours_still_counts_and_one_outside_does_not(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let (inside, outside) = (Uuid::now_v7(), Uuid::now_v7());
        insert_try(&pool, inside, 24 * 3600 - 120).await;
        insert_try(&pool, outside, 24 * 3600 + 120).await;
        for minutes in 1..=19 {
            insert_try(&pool, inside, minutes * 60).await;
            insert_try(&pool, outside, minutes * 60).await;
        }
        let (code_inside, code_outside) = (unique_code_for(inside), unique_code_for(outside));
        issue(&repository, &code_inside).await;
        issue(&repository, &code_outside).await;

        assert_eq!(
            repository
                .record_attempt(&code_inside, &action(&code_inside))
                .await
                .unwrap(),
            Attempt::Capped
        );
        assert_eq!(
            repository
                .record_attempt(&code_outside, &action(&code_outside))
                .await
                .unwrap(),
            Attempt::Counted
        );
        assert!(repository.capped(inside, &SEND_LIMITS).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn confirming_forgets_every_try_of_that_code_and_no_other(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let mut code = purge_code_for(Uuid::now_v7(), Uuid::now_v7());
        let other = unique_code_for(code.user_id());
        issue(&repository, &code).await;
        issue(&repository, &other).await;
        for seconds in [3000, 2000, 1000] {
            insert_try_of_code(&pool, code.user_id(), code.id(), seconds).await;
        }
        insert_try_of_code(&pool, code.user_id(), other.id(), 10).await;
        let now = shared_kernel::now();
        assert!(code.take_try(now));
        assert!(code.confirm(&secret(), "123456", now));

        assert!(
            repository
                .confirm(&code, &action(&code), &[purge_confirmed(&code)])
                .await
                .unwrap()
        );

        assert!(try_ages_of(&pool, code.id()).await.is_empty());
        assert_eq!(try_ages_of(&pool, other.id()).await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_confirmation_that_loses_the_race_forgets_no_try(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let mut code = purge_code_for(Uuid::now_v7(), Uuid::now_v7());
        issue(&repository, &code).await;
        insert_try_of_code(&pool, code.user_id(), code.id(), 60).await;
        sqlx::query("UPDATE auth.login_codes SET used_at = now() WHERE id = $1")
            .bind(code.id())
            .execute(&pool)
            .await
            .unwrap();
        let now = shared_kernel::now();
        assert!(code.take_try(now));
        assert!(code.confirm(&secret(), "123456", now));

        assert!(
            !repository
                .confirm(&code, &action(&code), &[purge_confirmed(&code)])
                .await
                .unwrap()
        );

        assert_eq!(tries_of(&pool, code.user_id()).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_inbox_entry_is_recorded_once_even_when_the_user_limit_holds_the_code(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        for hour in 1..=20 {
            insert_sent_to_user(&pool, user_id, hour * 3600 - 60).await;
        }
        let limited = unique_code_for(user_id);
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserRegistered",
        };

        let once = repository
            .issue(
                &limited,
                &SEND_LIMITS,
                &action(&limited),
                &[event(&limited)],
                Some(&entry),
            )
            .await
            .unwrap();
        let twice = repository
            .issue(
                &limited,
                &SEND_LIMITS,
                &action(&limited),
                &[event(&limited)],
                Some(&entry),
            )
            .await
            .unwrap();

        assert_eq!(once, Issue::Limited);
        assert_eq!(twice, Issue::AlreadyProcessed);
        let recorded: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(recorded, 1);
        assert!(outbox_types(&pool).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_attempts_table_has_the_user_time_index_and_no_foreign_key(pool: PgPool) {
        migrate(&pool).await;

        let indexed: Vec<String> = sqlx::query_scalar(
            "SELECT indexdef FROM pg_indexes
             WHERE schemaname = 'auth' AND tablename = 'login_code_attempts'
               AND indexname <> 'login_code_attempts_pkey'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let foreign_keys: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_constraint
             WHERE conrelid = 'auth.login_code_attempts'::regclass AND contype = 'f'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(indexed.len(), 1);
        assert!(indexed[0].contains("(user_id, attempted_at)"));
        assert_eq!(foreign_keys, 0);
        insert_try(&pool, Uuid::now_v7(), 1).await;
    }

    #[sqlx::test(migrations = false)]
    async fn issuing_trying_and_confirming_for_one_user_in_parallel_never_deadlock(pool: PgPool) {
        migrate(&pool).await;
        let repository = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let user_id = Uuid::now_v7();
        for minutes in 1..=12 {
            insert_try(&pool, user_id, minutes * 60).await;
        }
        let purge_codes: Vec<LoginCode> = (0..6)
            .map(|_| purge_code_for(user_id, Uuid::now_v7()))
            .collect();
        for code in &purge_codes {
            issue(&repository, code).await;
        }

        let tasks: Vec<_> = (0..48)
            .map(|index| {
                let repository = repository.clone();
                let purge_code = purge_codes[index % purge_codes.len()].clone();
                tokio::spawn(async move {
                    tokio::time::timeout(std::time::Duration::from_secs(60), async {
                        match index % 4 {
                            0 => {
                                issue(&repository, &unique_code_for(user_id)).await;
                            }
                            1 => {
                                repository
                                    .record_attempt(&purge_code, &action(&purge_code))
                                    .await
                                    .unwrap();
                            }
                            2 => {
                                let mut submitted = purge_code;
                                let now = shared_kernel::now();
                                assert!(submitted.take_try(now));
                                assert!(submitted.confirm(&secret(), "123456", now));
                                repository
                                    .confirm(
                                        &submitted,
                                        &action(&submitted),
                                        &[purge_confirmed(&submitted)],
                                    )
                                    .await
                                    .unwrap();
                            }
                            _ => {
                                let stranger = code_for(
                                    Uuid::now_v7(),
                                    LoginCodePurpose::Login,
                                    "shared@example.com",
                                );
                                issue(&repository, &stranger).await;
                            }
                        }
                    })
                    .await
                    .unwrap();
                })
            })
            .collect();
        for task in tasks {
            task.await.unwrap();
        }

        let codes: i64 =
            sqlx::query_scalar("SELECT count(*) FROM auth.login_codes WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(codes <= 20);
        assert!(tries_of(&pool, user_id).await <= 20);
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
