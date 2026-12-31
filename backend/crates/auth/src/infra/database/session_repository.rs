use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::login_code_repository::forget_tries;
use super::{INBOX, corrupt};
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::login_code::{LoginCode, MAX_ATTEMPTS};
use crate::enterprise::entities::session::{Session, SessionRecord};
use crate::enterprise::value_objects::secret::SecretHash;

macro_rules! select_sessions {
    () => {
        "SELECT id, user_id, token_hash, device_hash, ip, user_agent, created_at, expires_at,
                ended_at
         FROM auth.sessions"
    };
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    id: Uuid,
    user_id: Uuid,
    token_hash: String,
    device_hash: Option<String>,
    ip: Option<String>,
    user_agent: Option<String>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
}

impl SessionRow {
    fn into_session(self) -> Result<Session, RepositoryError> {
        Session::restore(SessionRecord {
            id: self.id,
            user_id: self.user_id,
            token_hash: SecretHash::restore(&self.token_hash).map_err(corrupt)?,
            device_hash: self
                .device_hash
                .as_deref()
                .map(SecretHash::restore)
                .transpose()
                .map_err(corrupt)?,
            ip: self.ip,
            user_agent: self.user_agent,
            created_at: self.created_at,
            expires_at: self.expires_at,
            ended_at: self.ended_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgSessionRepository {
    pool: PgPool,
}

impl PgSessionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SessionRepository for PgSessionRepository {
    async fn find_active(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Session>, RepositoryError> {
        sqlx::query_as::<_, SessionRow>(concat!(
            select_sessions!(),
            " WHERE user_id = $1 AND id = $2 AND ended_at IS NULL AND expires_at > $3"
        ))
        .bind(user_id)
        .bind(id)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?
        .map(SessionRow::into_session)
        .transpose()
    }

    async fn list_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<Session>, RepositoryError> {
        let items = sqlx::query_as::<_, SessionRow>(concat!(
            select_sessions!(),
            " WHERE user_id = $1 AND ended_at IS NULL AND expires_at > $2
              ORDER BY created_at DESC, id DESC LIMIT $3 OFFSET $4"
        ))
        .bind(user_id)
        .bind(now)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SessionRow::into_session)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.sessions
             WHERE user_id = $1 AND ended_at IS NULL AND expires_at > $2",
        )
        .bind(user_id)
        .bind(now)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn all_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Vec<Session>, RepositoryError> {
        sqlx::query_as::<_, SessionRow>(concat!(
            select_sessions!(),
            " WHERE user_id = $1 AND ended_at IS NULL AND expires_at > $2
              ORDER BY created_at DESC, id DESC"
        ))
        .bind(user_id)
        .bind(now)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SessionRow::into_session)
        .collect()
    }

    async fn knows_device(
        &self,
        user_id: Uuid,
        device: &SecretHash,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM auth.sessions WHERE user_id = $1 AND device_hash = $2)",
        )
        .bind(user_id)
        .bind(device.as_str())
        .fetch_one(&self.pool)
        .await?)
    }

    async fn open(
        &self,
        session: &Session,
        used_code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let used_at = used_code.used_at().unwrap_or(session.created_at());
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

        sqlx::query(
            "INSERT INTO auth.sessions
               (id, user_id, token_hash, device_hash, ip, user_agent, created_at, expires_at,
                ended_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(session.id())
        .bind(session.user_id())
        .bind(session.token_hash().as_str())
        .bind(session.device_hash().map(SecretHash::as_str))
        .bind(session.ip())
        .bind(session.user_agent())
        .bind(session.created_at())
        .bind(session.expires_at())
        .bind(session.ended_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn confirm_contact_change(
        &self,
        used_code: &LoginCode,
        kept: Uuid,
        ended_at: DateTime<Utc>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let used_at = used_code.used_at().unwrap_or(ended_at);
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

        sqlx::query(
            "UPDATE auth.sessions SET ended_at = $3
             WHERE user_id = $1 AND id <> $2 AND ended_at IS NULL",
        )
        .bind(used_code.user_id())
        .bind(kept)
        .bind(ended_at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn save(
        &self,
        session: &Session,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated =
            sqlx::query("UPDATE auth.sessions SET ended_at = $3 WHERE id = $1 AND user_id = $2")
                .bind(session.id())
                .bind(session.user_id())
                .bind(session.ended_at())
                .execute(&mut *tx)
                .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("auth.sessions".to_string()));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn end(
        &self,
        user_id: Uuid,
        ids: &[Uuid],
        ended_at: DateTime<Utc>,
        action: &ActionPerformed,
        entry: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = entry
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(false);
        }

        let ended = sqlx::query(
            "UPDATE auth.sessions SET ended_at = $3
             WHERE user_id = $1 AND id = ANY($2) AND ended_at IS NULL",
        )
        .bind(user_id)
        .bind(ids)
        .bind(ended_at)
        .execute(&mut *tx)
        .await?;
        if ended.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::Caller;
    use shared_kernel::events::UserConfirmed;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::repositories::traits::login_activity_repository::LoginActivityRepository;
    use crate::application::repositories::traits::login_code_repository::{
        Attempt, LoginCodeRepository,
    };
    use crate::enterprise::entities::login_activity::{LoginActivity, Source};
    use crate::enterprise::entities::login_code::SEND_LIMITS;
    use crate::enterprise::value_objects::contact::Contact;
    use crate::enterprise::value_objects::login_code::code::Code;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
    use crate::infra::database::login_activity_repository::PgLoginActivityRepository;
    use crate::infra::database::login_code_repository::PgLoginCodeRepository;
    use crate::infra::database::testing::{migrate, outbox_types};

    fn secret() -> CodeSecret {
        CodeSecret::new(&[7; 32]).unwrap()
    }

    fn action(id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "auth.session.test", "session", id)
    }

    fn session_of(user_id: Uuid) -> Session {
        Session::new(
            user_id,
            SecretHash::of(&Uuid::now_v7().to_string()),
            Some("203.0.113.7"),
            Some("Mozilla/5.0"),
        )
        .unwrap()
    }

    async fn issued_code(pool: &PgPool, user_id: Uuid) -> LoginCode {
        let code = LoginCode::new(
            user_id,
            LoginCodePurpose::SignUp,
            None,
            Channel::Email,
            &format!("{}@example.com", Uuid::now_v7()),
            secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap();
        PgLoginCodeRepository::new(pool.clone())
            .issue(&code, &SEND_LIMITS, &action(code.id()), &[], None)
            .await
            .unwrap();
        code
    }

    fn accept(code: &mut LoginCode) {
        let now = Utc::now();
        assert!(code.take_try(now));
        assert!(code.confirm(&secret(), "123456", now));
    }

    async fn opened(pool: &PgPool, user_id: Uuid) -> Session {
        open(pool, session_of(user_id)).await
    }

    async fn open(pool: &PgPool, session: Session) -> Session {
        let mut code = issued_code(pool, session.user_id()).await;
        accept(&mut code);
        assert!(
            PgSessionRepository::new(pool.clone())
                .open(&session, &code, &action(session.id()), &[])
                .await
                .unwrap()
        );
        session
    }

    #[sqlx::test(migrations = false)]
    async fn opening_a_session_uses_the_code_and_publishes_in_one_transaction(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let mut code = issued_code(&pool, user_id).await;
        accept(&mut code);
        let session = session_of(user_id).with_device(SecretHash::of("browser"));
        let confirmed = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id,
                channel: None,
            },
        );

        let opened = repository
            .open(&session, &code, &action(session.id()), &[confirmed])
            .await
            .unwrap();

        assert!(opened);
        let stored = repository
            .find_active(user_id, session.id(), Utc::now())
            .await
            .unwrap();
        assert_eq!(stored, Some(session.clone()));
        let used_at: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT used_at FROM auth.login_codes WHERE id = $1")
                .bind(code.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(used_at.is_some());
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed", "UserConfirmed"]
        );
    }

    async fn tries_left(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.login_activity")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_login_forgets_its_counted_try_and_the_earlier_ones_of_a_known_browser(pool: PgPool) {
        migrate(&pool).await;
        let activity = PgLoginActivityRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let contact = Contact::parse("ana@example.com").unwrap();
        let known = Source::Browser(SecretHash::of("known"));

        for (source, left) in [(None, 2), (Some(known), 2)] {
            let mut last = None;
            for _ in 0..3 {
                let now = shared_kernel::now();
                let tried = LoginActivity::login_try(
                    &secret(),
                    &contact,
                    Some(user_id),
                    source.as_ref(),
                    now,
                );
                activity.record_try(&tried).await.unwrap();
                last = Some(tried);
            }
            let mut code = issued_code(&pool, user_id).await.tried_by(last);
            accept(&mut code);
            let session = session_of(user_id);

            assert!(
                PgSessionRepository::new(pool.clone())
                    .open(&session, &code, &action(session.id()), &[])
                    .await
                    .unwrap()
            );
            assert_eq!(tries_left(&pool).await, left, "{source:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_contact_change_forgets_only_the_try_counted_for_it(pool: PgPool) {
        migrate(&pool).await;
        let activity = PgLoginActivityRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let kept = opened(&pool, user_id).await;
        let now = shared_kernel::now();
        let tried = || LoginActivity::confirmation_try(&secret(), user_id, None, now);
        let (wrong, counted) = (tried(), tried());
        for tried in [&wrong, &counted] {
            activity.record_try(tried).await.unwrap();
        }
        let mut code = issued_code(&pool, user_id).await.tried_by(Some(counted));
        accept(&mut code);

        assert!(
            PgSessionRepository::new(pool.clone())
                .confirm_contact_change(&code, kept.id(), Utc::now(), &action(code.id()), &[])
                .await
                .unwrap()
        );

        assert_eq!(tries_left(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn confirming_a_contact_change_uses_the_code_and_ends_only_the_other_sessions(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let kept = opened(&pool, user_id).await;
        opened(&pool, user_id).await;
        let stranger = opened(&pool, Uuid::now_v7()).await;
        let mut code = issued_code(&pool, user_id).await;
        accept(&mut code);
        let confirmed = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::ContactChangeConfirmed {
                user_id,
                channel: Channel::Email,
                destination: code.destination().to_string(),
            },
        );
        let before = outbox_types(&pool).await.len();

        let done = repository
            .confirm_contact_change(
                &code,
                kept.id(),
                Utc::now(),
                &action(code.id()),
                &[confirmed],
            )
            .await
            .unwrap();

        assert!(done);
        let active: Vec<Uuid> = repository
            .all_active(user_id, Utc::now())
            .await
            .unwrap()
            .iter()
            .map(Session::id)
            .collect();
        assert_eq!(active, [kept.id()]);
        assert!(
            repository
                .find_active(stranger.user_id(), stranger.id(), Utc::now())
                .await
                .unwrap()
                .is_some()
        );
        let used_at: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT used_at FROM auth.login_codes WHERE id = $1")
                .bind(code.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(used_at.is_some());
        let types = outbox_types(&pool).await;
        assert_eq!(types.len(), before + 2);
        assert!(types.contains(&"ContactChangeConfirmed".to_string()));
    }

    #[sqlx::test(migrations = false)]
    async fn two_confirmations_at_once_use_the_code_and_publish_once(pool: PgPool) {
        migrate(&pool).await;
        let user_id = Uuid::now_v7();
        let kept = opened(&pool, user_id).await;
        let mut code = issued_code(&pool, user_id).await;
        accept(&mut code);
        let confirmed = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::ContactChangeConfirmed {
                user_id,
                channel: Channel::Email,
                destination: code.destination().to_string(),
            },
        );
        let before = outbox_types(&pool).await.len();
        let runs: Vec<_> = (0..2)
            .map(|_| {
                let repository = PgSessionRepository::new(pool.clone());
                let (code, confirmed, kept) = (code.clone(), confirmed.clone(), kept.id());
                tokio::spawn(async move {
                    repository
                        .confirm_contact_change(
                            &code,
                            kept,
                            Utc::now(),
                            &action(code.id()),
                            &[confirmed],
                        )
                        .await
                        .unwrap()
                })
            })
            .collect();

        let mut done = 0;
        for run in runs {
            if run.await.unwrap() {
                done += 1;
            }
        }

        assert_eq!(done, 1);
        let types = outbox_types(&pool).await;
        assert_eq!(types.len(), before + 2);
        assert_eq!(
            types
                .iter()
                .filter(|kind| kind.as_str() == "ContactChangeConfirmed")
                .count(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn confirming_a_contact_change_keeps_the_end_time_of_sessions_already_ended(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let kept = opened(&pool, user_id).await;
        let earlier = opened(&pool, user_id).await;
        let long_ago = Utc::now() - TimeDelta::days(3);
        sqlx::query("UPDATE auth.sessions SET ended_at = $2 WHERE id = $1")
            .bind(earlier.id())
            .bind(long_ago)
            .execute(&pool)
            .await
            .unwrap();
        let mut code = issued_code(&pool, user_id).await;
        accept(&mut code);

        assert!(
            repository
                .confirm_contact_change(&code, kept.id(), Utc::now(), &action(code.id()), &[])
                .await
                .unwrap()
        );

        let ended_at: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT ended_at FROM auth.sessions WHERE id = $1")
                .bind(earlier.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            ended_at.map(|at| at.timestamp_micros()),
            Some(long_ago.timestamp_micros())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_used_code_confirms_no_contact_change_and_ends_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let (kept, other) = (opened(&pool, user_id).await, opened(&pool, user_id).await);
        let mut code = issued_code(&pool, user_id).await;
        accept(&mut code);
        assert!(
            repository
                .confirm_contact_change(&code, kept.id(), Utc::now(), &action(code.id()), &[])
                .await
                .unwrap()
        );
        let third = opened(&pool, user_id).await;
        let before = outbox_types(&pool).await.len();

        let again = repository
            .confirm_contact_change(&code, kept.id(), Utc::now(), &action(code.id()), &[])
            .await
            .unwrap();

        assert!(!again);
        assert!(
            repository
                .find_active(user_id, third.id(), Utc::now())
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            repository
                .find_active(user_id, other.id(), Utc::now())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(outbox_types(&pool).await.len(), before);
    }

    #[sqlx::test(migrations = false)]
    async fn a_code_already_used_opens_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let mut code = issued_code(&pool, user_id).await;
        accept(&mut code);
        let first = session_of(user_id);
        let second = session_of(user_id);
        repository
            .open(&first, &code, &action(first.id()), &[])
            .await
            .unwrap();

        let again = repository
            .open(&second, &code, &action(second.id()), &[])
            .await
            .unwrap();

        assert!(!again);
        assert_eq!(
            repository
                .all_active(user_id, Utc::now())
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_try_after_others_reached_the_limit_is_refused_before_any_comparison(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let codes = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let mut read_early = issued_code(&pool, user_id).await;
        for _ in 0..MAX_ATTEMPTS {
            assert_eq!(
                codes
                    .record_attempt(&read_early, &action(read_early.id()))
                    .await
                    .unwrap(),
                Attempt::Counted
            );
        }
        assert!(read_early.take_try(Utc::now()));

        let counted = codes
            .record_attempt(&read_early, &action(read_early.id()))
            .await
            .unwrap();

        assert_eq!(counted, Attempt::Refused);
        assert!(
            repository
                .all_active(user_id, Utc::now())
                .await
                .unwrap()
                .is_empty()
        );
        let used_at: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT used_at FROM auth.login_codes WHERE id = $1")
                .bind(read_early.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(used_at, None);
    }

    async fn tries_of(pool: &PgPool, user_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.login_code_attempts WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn opening_a_session_forgets_every_try_of_the_code(pool: PgPool) {
        migrate(&pool).await;
        let codes = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let mut code = issued_code(&pool, user_id).await;
        for _ in 0..2 {
            assert_eq!(
                codes
                    .record_attempt(&code, &action(code.id()))
                    .await
                    .unwrap(),
                Attempt::Counted
            );
        }
        accept(&mut code);
        let session = session_of(user_id);

        assert!(
            PgSessionRepository::new(pool.clone())
                .open(&session, &code, &action(session.id()), &[])
                .await
                .unwrap()
        );

        assert_eq!(tries_of(&pool, user_id).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn two_logins_at_once_with_the_right_code_leave_no_try(pool: PgPool) {
        migrate(&pool).await;
        let codes = std::sync::Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let repository = std::sync::Arc::new(PgSessionRepository::new(pool.clone()));
        let user_id = Uuid::now_v7();
        let code = issued_code(&pool, user_id).await;

        let tasks: Vec<_> = (0..2)
            .map(|_| {
                let (codes, repository) = (codes.clone(), repository.clone());
                let mut submitted = code.clone();
                tokio::spawn(async move {
                    if codes
                        .record_attempt(&submitted, &action(submitted.id()))
                        .await
                        .unwrap()
                        != Attempt::Counted
                    {
                        return false;
                    }
                    accept(&mut submitted);
                    let session = session_of(user_id);
                    repository
                        .open(&session, &submitted, &action(session.id()), &[])
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut opened = 0;
        for task in tasks {
            if task.await.unwrap() {
                opened += 1;
            }
        }

        assert_eq!(opened, 1);
        assert_eq!(tries_of(&pool, user_id).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn confirming_a_contact_change_forgets_every_try_of_the_code(pool: PgPool) {
        migrate(&pool).await;
        let codes = PgLoginCodeRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let mut code = issued_code(&pool, user_id).await;
        for _ in 0..2 {
            assert_eq!(
                codes
                    .record_attempt(&code, &action(code.id()))
                    .await
                    .unwrap(),
                Attempt::Counted
            );
        }
        accept(&mut code);

        assert!(
            PgSessionRepository::new(pool.clone())
                .confirm_contact_change(&code, Uuid::now_v7(), Utc::now(), &action(code.id()), &[])
                .await
                .unwrap()
        );

        assert_eq!(tries_of(&pool, user_id).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_code_confirmed_after_it_expired_opens_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let stored = issued_code(&pool, user_id).await;
        let late = stored.expires_at() + TimeDelta::seconds(1);
        let confirmed_late =
            LoginCode::restore(crate::enterprise::entities::login_code::LoginCodeRecord {
                id: stored.id(),
                user_id,
                purpose: stored.purpose(),
                purge_request_id: None,
                channel: stored.channel(),
                destination: stored.destination().to_string(),
                code_hash: stored.code_hash().to_string(),
                attempts: 0,
                expires_at: stored.expires_at(),
                used_at: Some(late),
                created_at: stored.created_at(),
            })
            .unwrap();
        let session = session_of(user_id);

        let opened = repository
            .open(&session, &confirmed_late, &action(session.id()), &[])
            .await
            .unwrap();

        assert!(!opened);
        assert!(
            repository
                .all_active(user_id, Utc::now())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_failed_open_leaves_no_session_action_or_event(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let mut code = issued_code(&pool, user_id).await;
        accept(&mut code);
        let first = session_of(user_id);
        repository
            .open(&first, &code, &action(first.id()), &[])
            .await
            .unwrap();
        let before = outbox_types(&pool).await;
        let second = session_of(user_id);
        let confirmed = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id,
                channel: None,
            },
        );

        let again = repository
            .open(&second, &code, &action(second.id()), &[confirmed])
            .await
            .unwrap();

        assert!(!again);
        assert_eq!(outbox_types(&pool).await, before);
        assert_eq!(
            repository
                .find_active(user_id, second.id(), Utc::now())
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn end_ignores_sessions_of_other_users_and_writes_no_action_when_nothing_ends(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let session = opened(&pool, user_id).await;
        let before = outbox_types(&pool).await;

        let by_stranger = repository
            .end(
                Uuid::now_v7(),
                &[session.id()],
                Utc::now(),
                &action(session.id()),
                None,
            )
            .await
            .unwrap();

        assert!(by_stranger);
        assert!(
            repository
                .find_active(user_id, session.id(), Utc::now())
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(outbox_types(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn the_token_hash_is_unique_and_the_token_is_never_stored(pool: PgPool) {
        migrate(&pool).await;
        let session = opened(&pool, Uuid::now_v7()).await;

        let stored: String = sqlx::query_scalar("SELECT token_hash FROM auth.sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        let duplicate = sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, token_hash, created_at, expires_at)
             VALUES ($1, $2, $3, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(&stored)
        .execute(&pool)
        .await;

        assert_eq!(stored, session.token_hash().as_str());
        assert_eq!(stored.len(), 64);
        assert!(duplicate.is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn lists_only_active_sessions_newest_first_with_the_total(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let older = opened(&pool, user_id).await;
        let newer = opened(&pool, user_id).await;
        let mut ended = opened(&pool, user_id).await;
        ended.end(Utc::now());
        repository.save(&ended, &action(ended.id())).await.unwrap();
        opened(&pool, Uuid::now_v7()).await;

        let page = repository
            .list_active(
                user_id,
                Utc::now(),
                &PageRequest::new(Some(1), Some(1)).unwrap(),
            )
            .await
            .unwrap();
        let all = repository.all_active(user_id, Utc::now()).await.unwrap();

        assert_eq!(page.total, 2);
        assert_eq!(page.items, vec![newer.clone()]);
        assert_eq!(all, vec![newer, older]);
    }

    #[sqlx::test(migrations = false)]
    async fn an_expired_session_is_not_active(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let session = opened(&pool, user_id).await;

        let later = session.expires_at() + TimeDelta::seconds(1);

        assert_eq!(
            repository
                .find_active(user_id, session.id(), later)
                .await
                .unwrap(),
            None
        );
        assert!(
            repository
                .all_active(user_id, later)
                .await
                .unwrap()
                .is_empty()
        );
    }

    async fn knows_a_browser_for_each_person_who_signed_in_on_it(
        repository: &dyn SessionRepository,
        [ana, bruno, stranger]: [Uuid; 3],
    ) {
        for (user_id, browser, known) in [
            (ana, "shared", true),
            (bruno, "shared", true),
            (ana, "ana's", true),
            (bruno, "ana's", false),
            (stranger, "shared", false),
            (ana, "made up", false),
        ] {
            let device = SecretHash::of(browser);

            let knows = repository.knows_device(user_id, &device).await.unwrap();

            assert_eq!(knows, known, "{browser}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_browser_is_known_to_who_signed_in_on_it_and_stays_known_after_the_logout(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let people = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let [ana, bruno, stranger] = people;
        let mut sessions = vec![
            session_of(ana).with_device(SecretHash::of("ana's")),
            session_of(ana).with_device(SecretHash::of("shared")),
            session_of(bruno).with_device(SecretHash::of("shared")),
            session_of(stranger),
        ];
        let repository = PgSessionRepository::new(pool.clone());
        for session in &sessions {
            open(&pool, session.clone()).await;
        }

        knows_a_browser_for_each_person_who_signed_in_on_it(&repository, people).await;
        let fake = FakeSessionRepository::with(sessions.clone());
        knows_a_browser_for_each_person_who_signed_in_on_it(&fake, people).await;

        for session in &mut sessions {
            session.end(Utc::now());
            let logout = action(session.id());
            repository.save(session, &logout).await.unwrap();
        }
        knows_a_browser_for_each_person_who_signed_in_on_it(&repository, people).await;
        let fake = FakeSessionRepository::with(sessions);
        knows_a_browser_for_each_person_who_signed_in_on_it(&fake, people).await;
    }

    #[sqlx::test(migrations = false)]
    async fn save_stays_with_the_user_of_the_session(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let session = opened(&pool, Uuid::now_v7()).await;
        let stranger = Session::restore(SessionRecord {
            id: session.id(),
            user_id: Uuid::now_v7(),
            token_hash: session.token_hash().clone(),
            device_hash: None,
            ip: None,
            user_agent: None,
            created_at: session.created_at(),
            expires_at: session.expires_at(),
            ended_at: Some(Utc::now()),
        })
        .unwrap();

        assert!(matches!(
            repository.save(&stranger, &action(session.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn end_records_the_inbox_entry_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let session = opened(&pool, user_id).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserRemoved",
        };

        let first = repository
            .end(
                user_id,
                &[session.id()],
                Utc::now(),
                &action(user_id),
                Some(&entry),
            )
            .await
            .unwrap();
        let second = repository
            .end(
                user_id,
                &[session.id()],
                Utc::now(),
                &action(user_id),
                Some(&entry),
            )
            .await
            .unwrap();

        assert!(first);
        assert!(!second);
        assert!(
            repository
                .all_active(user_id, Utc::now())
                .await
                .unwrap()
                .is_empty()
        );
    }
}
