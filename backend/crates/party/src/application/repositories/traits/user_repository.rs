use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Document, Email, Phone};
use uuid::Uuid;

use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::user::User;
use crate::enterprise::value_objects::contact::Contact;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TakenFields {
    pub email: bool,
    pub phone: bool,
    pub document: bool,
}

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, RepositoryError>;

    async fn find_by_contact(&self, contact: &Contact) -> Result<Option<User>, RepositoryError>;

    async fn find_by_document(&self, document: &Document) -> Result<Option<User>, RepositoryError>;

    async fn find_taken(
        &self,
        email: Option<&Email>,
        phone: &Phone,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<TakenFields, RepositoryError>;

    async fn list_unconfirmed(
        &self,
        created_before: DateTime<Utc>,
    ) -> Result<Vec<User>, RepositoryError>;

    async fn register(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn replace_unconfirmed(
        &self,
        replaced: &User,
        purge: &ActionPerformed,
        purged: &[EventEnvelope],
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn save(&self, user: &User, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn confirm(
        &self,
        user: &User,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;

    async fn remove(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn purge_unconfirmed(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;
}
