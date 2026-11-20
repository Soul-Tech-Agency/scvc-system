use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt, count, db_error};
use crate::application::repositories::traits::session_repository::{DataCounts, SessionRepository};
use crate::enterprise::entities::session::{Session, SessionFields};

pub(crate) struct PgSessionRepository {
    pool: PgPool,
}

impl PgSessionRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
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

impl TryFrom<SessionRow> for Session {
    type Error = RepositoryError;

    fn try_from(row: SessionRow) -> Result<Self, Self::Error> {
        Session::restore(SessionFields {
            id: row.id,
            user_id: row.user_id,
            token_hash: row.token_hash,
            ip: row.ip,
            user_agent: row.user_agent,
            created_at: row.created_at,
            expires_at: row.expires_at,
            ended_at: row.ended_at,
        })
        .map_err(corrupt)
    }
}

#[derive(FromRow)]
struct CountsRow {
    codes: i64,
    sessions: i64,
}

impl From<CountsRow> for DataCounts {
    fn from(row: CountsRow) -> Self {
        Self {
            codes: count(row.codes),
            sessions: count(row.sessions),
        }
    }
}

#[async_trait]
impl SessionRepository for PgSessionRepository {
    async fn register(
        &self,
        session: &Session,
        code_id: Uuid,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let used = sqlx::query(
            "UPDATE auth.login_codes SET used_at = $2 WHERE id = $1 AND used_at IS NULL",
        )
        .bind(code_id)
        .bind(session.created_at())
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        if used.rows_affected() != 1 {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO auth.sessions \
               (id, user_id, token_hash, ip, user_agent, created_at, expires_at, ended_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(session.id())
        .bind(session.user_id())
        .bind(session.token_hash())
        .bind(session.ip())
        .bind(session.user_agent())
        .bind(session.created_at())
        .bind(session.expires_at())
        .bind(session.ended_at())
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(true)
    }

    async fn find_active(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Session>, RepositoryError> {
        sqlx::query_as::<_, SessionRow>(
            "SELECT id, user_id, token_hash, ip, user_agent, created_at, expires_at, ended_at \
             FROM auth.sessions \
             WHERE id = $1 AND user_id = $2 AND ended_at IS NULL AND expires_at > $3",
        )
        .bind(id)
        .bind(user_id)
        .bind(now)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .map(Session::try_from)
        .transpose()
    }

    async fn list_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<Session>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.sessions \
             WHERE user_id = $1 AND ended_at IS NULL AND expires_at > $2",
        )
        .bind(user_id)
        .bind(now)
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        let rows = sqlx::query_as::<_, SessionRow>(
            "SELECT id, user_id, token_hash, ip, user_agent, created_at, expires_at, ended_at \
             FROM auth.sessions \
             WHERE user_id = $1 AND ended_at IS NULL AND expires_at > $2 \
             ORDER BY created_at DESC, id DESC \
             LIMIT $3 OFFSET $4",
        )
        .bind(user_id)
        .bind(now)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let items = rows
            .into_iter()
            .map(Session::try_from)
            .collect::<Result<_, _>>()?;
        Ok(Page { items, total })
    }

    async fn count_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.sessions \
             WHERE user_id = $1 AND ended_at IS NULL AND expires_at > $2",
        )
        .bind(user_id)
        .bind(now)
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(count(total))
    }

    async fn end(
        &self,
        session: &Session,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query("UPDATE auth.sessions SET ended_at = $2 WHERE id = $1 AND ended_at IS NULL")
            .bind(session.id())
            .bind(session.ended_at())
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)
    }

    async fn end_all(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        if let Some(entry) = inbox {
            if !inbox::record(&mut tx, INBOX, entry).await? {
                return Ok(false);
            }
        }
        sqlx::query(
            "UPDATE auth.sessions SET ended_at = $2 \
             WHERE user_id = $1 AND ended_at IS NULL AND expires_at > $2",
        )
        .bind(user_id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(true)
    }

    async fn count_user_data(&self, user_id: Uuid) -> Result<DataCounts, RepositoryError> {
        sqlx::query_as::<_, CountsRow>(
            "SELECT (SELECT count(*) FROM auth.login_codes WHERE user_id = $1) AS codes, \
                    (SELECT count(*) FROM auth.sessions WHERE user_id = $1) AS sessions",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map(DataCounts::from)
        .map_err(db_error)
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query("DELETE FROM auth.login_codes WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("DELETE FROM auth.sessions WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(true)
    }

    async fn count_stale(
        &self,
        codes_before: DateTime<Utc>,
        sessions_before: DateTime<Utc>,
    ) -> Result<DataCounts, RepositoryError> {
        sqlx::query_as::<_, CountsRow>(
            "SELECT (SELECT count(*) FROM auth.login_codes WHERE created_at < $1) AS codes, \
                    (SELECT count(*) FROM auth.sessions \
                     WHERE ended_at < $2 OR expires_at < $2) AS sessions",
        )
        .bind(codes_before)
        .bind(sessions_before)
        .fetch_one(&self.pool)
        .await
        .map(DataCounts::from)
        .map_err(db_error)
    }

    async fn clean_up(
        &self,
        codes_before: DateTime<Utc>,
        sessions_before: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<DataCounts, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let codes = sqlx::query("DELETE FROM auth.login_codes WHERE created_at < $1")
            .bind(codes_before)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        let sessions =
            sqlx::query("DELETE FROM auth.sessions WHERE ended_at < $1 OR expires_at < $1")
                .bind(sessions_before)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(DataCounts {
            codes: codes.rows_affected(),
            sessions: sessions.rows_affected(),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::Caller;
    use shared_kernel::events::UserConfirmed;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
    use crate::enterprise::entities::login_code::LoginCode;
    use crate::infra::database::login_code_repository::PgLoginCodeRepository;
    use crate::infra::database::test_support::{create_outbox, outbox_types};

    fn action() -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "auth.test",
            "session",
            Uuid::now_v7(),
        )
    }

    fn session(user_id: Uuid, created_at: DateTime<Utc>) -> Session {
        Session::new(
            user_id,
            Uuid::now_v7().to_string(),
            Some("10.0.0.1".into()),
            Some("Mozilla/5.0".into()),
            created_at,
        )
        .unwrap()
    }

    async fn stored_code(pool: &PgPool, user_id: Uuid, created_at: DateTime<Utc>) -> LoginCode {
        let code = LoginCode::new(
            user_id,
            LoginCodePurpose::SignUp,
            None,
            Channel::Email,
            "ana@example.com".into(),
            "hash".into(),
            created_at,
        )
        .unwrap();
        PgLoginCodeRepository::new(pool.clone())
            .register(&code, &action(), &[], None)
            .await
            .unwrap();
        code
    }

    async fn insert(repository: &PgSessionRepository, pool: &PgPool, session: &Session) {
        let code = stored_code(pool, session.user_id(), session.created_at()).await;
        assert!(
            repository
                .register(session, code.id(), &action(), &[])
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn register_uses_the_code_once_and_publishes_events(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let code = stored_code(&pool, user_id, Utc::now()).await;
        let first = session(user_id, Utc::now());
        let event = EventEnvelope::new(&Caller::system(None), &UserConfirmed { user_id });

        assert!(
            repository
                .register(&first, code.id(), &action(), &[event])
                .await
                .unwrap()
        );
        assert!(
            !repository
                .register(&session(user_id, Utc::now()), code.id(), &action(), &[])
                .await
                .unwrap()
        );

        let found = repository
            .find_active(user_id, first.id(), Utc::now())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found, first);
        let used = PgLoginCodeRepository::new(pool.clone())
            .find_latest(user_id, LoginCodePurpose::SignUp)
            .await
            .unwrap()
            .unwrap();
        assert!(used.used_at().is_some());
        assert_eq!(
            outbox_types(&pool).await,
            vec!["ActionPerformed", "ActionPerformed", "UserConfirmed"]
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn a_duplicate_token_is_a_conflict(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let first = session(user_id, Utc::now());
        insert(&repository, &pool, &first).await;
        let copy =
            Session::new(user_id, first.token_hash().into(), None, None, Utc::now()).unwrap();
        let code = stored_code(&pool, user_id, Utc::now()).await;

        assert!(matches!(
            repository.register(&copy, code.id(), &action(), &[]).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "sessions_token_hash_key"
        ));
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn lists_active_sessions_newest_first(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let now = Utc::now();
        let older = session(user_id, now - Duration::hours(2));
        let newer = session(user_id, now - Duration::hours(1));
        let expired = session(user_id, now - Duration::days(31));
        let other = session(Uuid::now_v7(), now);
        for item in [&older, &newer, &expired, &other] {
            insert(&repository, &pool, item).await;
        }

        let page = repository
            .list_active(user_id, now, &PageRequest::new(Some(1), Some(1)).unwrap())
            .await
            .unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items, vec![newer.clone()]);
        let page = repository
            .list_active(user_id, now, &PageRequest::new(Some(2), Some(1)).unwrap())
            .await
            .unwrap();
        assert_eq!(page.items, vec![older]);
        assert_eq!(repository.count_active(user_id, now).await.unwrap(), 2);
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn ends_one_session(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let mut target = session(Uuid::now_v7(), Utc::now());
        insert(&repository, &pool, &target).await;

        target.end(Utc::now());
        repository.end(&target, &action()).await.unwrap();

        assert!(
            repository
                .find_active(target.user_id(), target.id(), Utc::now())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn ends_all_sessions_once_per_event(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        insert(&repository, &pool, &session(user_id, Utc::now())).await;
        let other = session(Uuid::now_v7(), Utc::now());
        insert(&repository, &pool, &other).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserRemoved",
        };

        assert!(
            repository
                .end_all(user_id, Utc::now(), &action(), Some(&entry))
                .await
                .unwrap()
        );
        assert_eq!(
            repository.count_active(user_id, Utc::now()).await.unwrap(),
            0
        );
        assert_eq!(
            repository
                .count_active(other.user_id(), Utc::now())
                .await
                .unwrap(),
            1
        );
        insert(&repository, &pool, &session(user_id, Utc::now())).await;
        assert!(
            !repository
                .end_all(user_id, Utc::now(), &action(), Some(&entry))
                .await
                .unwrap()
        );
        assert_eq!(
            repository.count_active(user_id, Utc::now()).await.unwrap(),
            1
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn purges_a_users_codes_and_sessions(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        insert(&repository, &pool, &session(user_id, Utc::now())).await;
        insert(&repository, &pool, &session(other, Utc::now())).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.UserPurged",
        };

        assert_eq!(
            repository.count_user_data(user_id).await.unwrap(),
            DataCounts {
                codes: 1,
                sessions: 1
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

        assert_eq!(
            repository.count_user_data(user_id).await.unwrap(),
            DataCounts::default()
        );
        assert_eq!(
            repository.count_user_data(other).await.unwrap(),
            DataCounts {
                codes: 1,
                sessions: 1
            }
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn cleans_up_old_codes_and_long_finished_sessions(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgSessionRepository::new(pool.clone());
        let now = Utc::now();
        let user_id = Uuid::now_v7();
        let kept = session(user_id, now);
        insert(&repository, &pool, &kept).await;
        insert(
            &repository,
            &pool,
            &session(user_id, now - Duration::days(61)),
        )
        .await;
        let mut ended = session(user_id, now - Duration::days(40));
        insert(&repository, &pool, &ended).await;
        ended.end(now - Duration::days(31));
        repository.end(&ended, &action()).await.unwrap();
        let codes_before = now - Duration::hours(24);
        let sessions_before = now - Duration::days(30);

        let stale = repository
            .count_stale(codes_before, sessions_before)
            .await
            .unwrap();
        let deleted = repository
            .clean_up(codes_before, sessions_before, &action())
            .await
            .unwrap();

        assert_eq!(
            stale,
            DataCounts {
                codes: 2,
                sessions: 2
            }
        );
        assert_eq!(deleted, stale);
        assert_eq!(
            repository.count_user_data(user_id).await.unwrap(),
            DataCounts {
                codes: 1,
                sessions: 1
            }
        );
    }
}
