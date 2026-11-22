use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::company_repository::save_company;
use crate::application::queries::corrupt;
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
    email_verified_at: Option<DateTime<Utc>>,
    phone_verified_at: Option<DateTime<Utc>>,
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
            self.email_verified_at,
            self.phone_verified_at,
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
SELECT id, name, email, phone, document, confirmed_at, email_verified_at, phone_verified_at,
       created_at, deleted_at
FROM party.users
WHERE id = $1 AND deleted_at IS NULL";

const FIND_BY_ID_INCLUDING_REMOVED: &str = "
SELECT id, name, email, phone, document, confirmed_at, email_verified_at, phone_verified_at,
       created_at, deleted_at
FROM party.users
WHERE id = $1";

const FIND_UNCONFIRMED_BEFORE: &str = "
SELECT id, name, email, phone, document, confirmed_at, email_verified_at, phone_verified_at,
       created_at, deleted_at
FROM party.users
WHERE confirmed_at IS NULL AND created_at < $1
ORDER BY created_at, id";

const INSERT: &str = "
INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

const UPDATE: &str = "
UPDATE party.users SET name = $2, confirmed_at = $3, deleted_at = $4
WHERE id = $1 AND deleted_at IS NULL";

const CONFIRM: &str = "
UPDATE party.users SET confirmed_at = $2
WHERE id = $1 AND confirmed_at IS NULL";

const VERIFY_EMAIL: &str = "
UPDATE party.users SET email_verified_at = $3
WHERE id = $1 AND email = $2 AND deleted_at IS NULL";

const VERIFY_PHONE: &str = "
UPDATE party.users SET phone_verified_at = $3
WHERE id = $1 AND phone = $2 AND deleted_at IS NULL";

const DELETE: &str = "DELETE FROM party.users WHERE id = $1";

const DELETE_SCHEDULED_PURGE_REQUEST: &str = "
DELETE FROM party.user_purge_requests
WHERE id = $1 AND user_id = $2 AND status = 'scheduled'";

const DELETE_UNCONFIRMED: &str = "DELETE FROM party.users WHERE id = $1 AND confirmed_at IS NULL";

pub(crate) struct PgUserRepository {
    pool: PgPool,
    catalog: Arc<[&'static str]>,
}

impl PgUserRepository {
    pub(crate) fn new(pool: PgPool, catalog: Arc<[&'static str]>) -> Self {
        Self { pool, catalog }
    }

    async fn exists(&self, sql: &'static str, value: &str) -> Result<bool, RepositoryError> {
        sqlx::query_scalar(sql)
            .bind(value)
            .fetch_one(&self.pool)
            .await
            .map_err(RepositoryError::from)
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
            .await?
            .map(UserRow::into_user)
            .transpose()
    }

    async fn find_by_id_including_removed(
        &self,
        id: Uuid,
    ) -> Result<Option<User>, RepositoryError> {
        sqlx::query_as::<_, UserRow>(FIND_BY_ID_INCLUDING_REMOVED)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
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
            .await?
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
        let mut tx = self.pool.begin().await?;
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
            .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        Ok(tx.commit().await?)
    }

    async fn update(&self, user: &User, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        update_user(&mut tx, user).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        Ok(tx.commit().await?)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let recorded = inbox::record(&mut tx, INBOX, entry).await?;
        tx.commit().await?;
        Ok(recorded)
    }

    async fn confirm(
        &self,
        user: &User,
        entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let confirmed = sqlx::query(CONFIRM)
            .bind(user.id())
            .bind(user.confirmed_at())
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if confirmed > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn verify_contact(
        &self,
        user: &User,
        channel: Channel,
        entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        let (query, destination, verified_at) = match channel {
            Channel::Email => (
                VERIFY_EMAIL,
                user.email().as_str(),
                user.email_verified_at(),
            ),
            Channel::WhatsApp => (
                VERIFY_PHONE,
                user.phone().as_str(),
                user.phone_verified_at(),
            ),
        };
        let verified = sqlx::query(query)
            .bind(user.id())
            .bind(destination)
            .bind(verified_at)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if verified > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn remove(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        for company in companies {
            save_company(&mut tx, company, &self.catalog).await?;
        }
        update_user(&mut tx, user).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        Ok(tx.commit().await?)
    }

    async fn purge(
        &self,
        user: &User,
        companies: &[Company],
        purge_request_id: Uuid,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let claimed = sqlx::query(DELETE_SCHEDULED_PURGE_REQUEST)
            .bind(purge_request_id)
            .bind(user.id())
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if claimed == 0 {
            return Ok(false);
        }
        for company in companies {
            save_company(&mut tx, company, &self.catalog).await?;
        }
        sqlx::query(DELETE)
            .bind(user.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn purge_unconfirmed(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query(DELETE_UNCONFIRMED)
            .bind(user.id())
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if deleted == 0 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(true)
    }
}

async fn update_user(conn: &mut sqlx::PgConnection, user: &User) -> Result<(), RepositoryError> {
    let updated = sqlx::query(UPDATE)
        .bind(user.id())
        .bind(user.name())
        .bind(user.confirmed_at())
        .bind(user.deleted_at())
        .execute(conn)
        .await?
        .rows_affected();
    if updated == 0 {
        return Err(RepositoryError::Conflict("users_deleted_at".into()));
    }
    Ok(())
}
