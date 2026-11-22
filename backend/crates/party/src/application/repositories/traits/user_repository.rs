use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use uuid::Uuid;

use crate::enterprise::entities::{Company, User};

#[async_trait]
pub(crate) trait UserRepository: Send + Sync {
    async fn exists_email(&self, email: &Email) -> Result<bool, RepositoryError>;
    async fn exists_phone(&self, phone: &Phone) -> Result<bool, RepositoryError>;
    async fn exists_document(&self, document: &Document) -> Result<bool, RepositoryError>;
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, RepositoryError>;
    async fn find_by_id_including_removed(&self, id: Uuid)
    -> Result<Option<User>, RepositoryError>;
    async fn find_unconfirmed_before(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<User>, RepositoryError>;
    async fn register(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;
    async fn update(&self, user: &User, action: &ActionPerformed) -> Result<(), RepositoryError>;
    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;
    async fn confirm(
        &self,
        user: &User,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
    async fn verify_contact(
        &self,
        user: &User,
        channel: Channel,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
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
        purge_request_id: Uuid,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;
    async fn purge_unconfirmed(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;
}
