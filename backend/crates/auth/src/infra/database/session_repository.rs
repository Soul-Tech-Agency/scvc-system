use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::login_code::{LoginCode, MAX_ATTEMPTS};
use crate::enterprise::entities::session::{Session, SessionRecord};
use crate::enterprise::value_objects::secret::SecretHash;

macro_rules! select_sessions {
    () => {
        "SELECT id, user_id, token_hash, ip, user_agent, created_at, expires_at, ended_at
         FROM auth.sessions"
    };
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    id: Uuid,
    user_id: Uuid,
    token_hash: String,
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

        sqlx::query(
            "INSERT INTO auth.sessions
               (id, user_id, token_hash, ip, user_agent, created_at, expires_at, ended_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(session.id())
        .bind(session.user_id())
        .bind(session.token_hash().as_str())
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
    use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
    use crate::enterprise::entities::login_code::SEND_LIMITS;
    use crate::enterprise::value_objects::login_code::code::Code;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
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
        let mut code = issued_code(pool, user_id).await;
        accept(&mut code);
        let session = session_of(user_id);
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
        let session = session_of(user_id);
        let confirmed = EventEnvelope::new(&Caller::system(None), &UserConfirmed { user_id });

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
            assert!(
                codes
                    .record_attempt(&read_early, &action(read_early.id()))
                    .await
                    .unwrap()
            );
        }
        assert!(read_early.take_try(Utc::now()));

        let counted = codes
            .record_attempt(&read_early, &action(read_early.id()))
            .await
            .unwrap();

        assert!(!counted);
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
        let confirmed = EventEnvelope::new(&Caller::system(None), &UserConfirmed { user_id });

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

    #[sqlx::test(migrations = false)]
    async fn save_stays_with_the_user_of_the_session(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let session = opened(&pool, Uuid::now_v7()).await;
        let stranger = Session::restore(SessionRecord {
            id: session.id(),
            user_id: Uuid::now_v7(),
            token_hash: session.token_hash().clone(),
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
