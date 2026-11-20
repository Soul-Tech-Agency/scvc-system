use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Document, Email, Phone};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::company_repository::save_company;
use crate::application::queries::{corrupt, repository_error};
use crate::application::repositories::UserRepository;
use crate::enterprise::entities::{Company, User};

const INBOX: &str = "party.inbox";

#[derive(FromRow)]
struct UserRow {
    id: Uuid,
    name: String,
    email: String,
    phone: String,
    document: String,
    confirmed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl UserRow {
    fn into_user(self) -> Result<User, RepositoryError> {
        User::restore(
            self.id,
            self.name,
            Email::new(&self.email).map_err(corrupt)?,
            Phone::new(&self.phone).map_err(corrupt)?,
            Document::new(&self.document).map_err(corrupt)?,
            self.confirmed_at,
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

const EXISTS_EMAIL: &str =
    "SELECT EXISTS (SELECT 1 FROM party.users WHERE email = $1 AND deleted_at IS NULL)";
const EXISTS_PHONE: &str =
    "SELECT EXISTS (SELECT 1 FROM party.users WHERE phone = $1 AND deleted_at IS NULL)";
const EXISTS_DOCUMENT: &str =
    "SELECT EXISTS (SELECT 1 FROM party.users WHERE document = $1 AND deleted_at IS NULL)";

const FIND_BY_ID: &str = "
SELECT id, name, email, phone, document, confirmed_at, created_at, deleted_at
FROM party.users
WHERE id = $1 AND deleted_at IS NULL";

const FIND_UNCONFIRMED_BEFORE: &str = "
SELECT id, name, email, phone, document, confirmed_at, created_at, deleted_at
FROM party.users
WHERE confirmed_at IS NULL AND created_at < $1
ORDER BY created_at, id";

const INSERT: &str = "
INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

const UPDATE: &str = "
UPDATE party.users SET name = $2, confirmed_at = $3, deleted_at = $4
WHERE id = $1";

const CONFIRM: &str = "
UPDATE party.users SET confirmed_at = $2
WHERE id = $1 AND confirmed_at IS NULL";

const DELETE: &str = "DELETE FROM party.users WHERE id = $1";

const DELETE_UNCONFIRMED: &str = "DELETE FROM party.users WHERE id = $1 AND confirmed_at IS NULL";

pub(crate) struct PgUserRepository {
    pool: PgPool,
}

impl PgUserRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn exists(&self, sql: &'static str, value: &str) -> Result<bool, RepositoryError> {
        sqlx::query_scalar(sql)
            .bind(value)
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)
    }
}

#[async_trait]
impl UserRepository for PgUserRepository {
    async fn exists_email(&self, email: &Email) -> Result<bool, RepositoryError> {
        self.exists(EXISTS_EMAIL, email.as_str()).await
    }

    async fn exists_phone(&self, phone: &Phone) -> Result<bool, RepositoryError> {
        self.exists(EXISTS_PHONE, phone.as_str()).await
    }

    async fn exists_document(&self, document: &Document) -> Result<bool, RepositoryError> {
        self.exists(EXISTS_DOCUMENT, document.as_str()).await
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, RepositoryError> {
        sqlx::query_as::<_, UserRow>(FIND_BY_ID)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(repository_error)?
            .map(UserRow::into_user)
            .transpose()
    }

    async fn find_unconfirmed_before(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<User>, RepositoryError> {
        sqlx::query_as::<_, UserRow>(FIND_UNCONFIRMED_BEFORE)
            .bind(cutoff)
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?
            .into_iter()
            .map(UserRow::into_user)
            .collect()
    }

    async fn register(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        sqlx::query(INSERT)
            .bind(user.id())
            .bind(user.name())
            .bind(user.email().as_str())
            .bind(user.phone().as_str())
            .bind(user.document().as_str())
            .bind(user.confirmed_at())
            .bind(user.created_at())
            .bind(user.deleted_at())
            .execute(&mut *tx)
            .await
            .map_err(repository_error)?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(repository_error)
    }

    async fn update(&self, user: &User, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        update_user(&mut tx, user).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(repository_error)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        let recorded = inbox::record(&mut tx, INBOX, entry).await?;
        tx.commit().await.map_err(repository_error)?;
        Ok(recorded)
    }

    async fn confirm(
        &self,
        user: &User,
        entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query(CONFIRM)
            .bind(user.id())
            .bind(user.confirmed_at())
            .execute(&mut *tx)
            .await
            .map_err(repository_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(repository_error)?;
        Ok(true)
    }

    async fn remove(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        for company in companies {
            save_company(&mut tx, company).await?;
        }
        update_user(&mut tx, user).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(repository_error)
    }

    async fn purge(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        for company in companies {
            save_company(&mut tx, company).await?;
        }
        sqlx::query(DELETE)
            .bind(user.id())
            .execute(&mut *tx)
            .await
            .map_err(repository_error)?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(repository_error)
    }

    async fn purge_unconfirmed(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        let deleted = sqlx::query(DELETE_UNCONFIRMED)
            .bind(user.id())
            .execute(&mut *tx)
            .await
            .map_err(repository_error)?
            .rows_affected();
        if deleted == 0 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await.map_err(repository_error)?;
        Ok(true)
    }
}

async fn update_user(conn: &mut sqlx::PgConnection, user: &User) -> Result<(), RepositoryError> {
    sqlx::query(UPDATE)
        .bind(user.id())
        .bind(user.name())
        .bind(user.confirmed_at())
        .bind(user.deleted_at())
        .execute(conn)
        .await
        .map_err(repository_error)?;
    Ok(())
}
