use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::company::{COMPANIES_A_DAY, COMPANIES_IN_ALL, Company};

pub const COMPANIES_A_DAY_CONFLICT: &str = "party.companies.created_in_a_day";
pub const COMPANIES_IN_ALL_CONFLICT: &str = "party.companies.created_in_all";
/// The unique index of the documents of the companies not removed.
pub const COMPANY_DOCUMENT_CONFLICT: &str = "companies_document_key";

/// `last_day` counts what the person created in the last 24 hours, the removed ones included;
/// `kept`, everything he created and isn't removed.
pub fn check_created(last_day: i64, kept: i64) -> Result<(), RepositoryError> {
    let reached = if kept >= COMPANIES_IN_ALL {
        COMPANIES_IN_ALL_CONFLICT
    } else if last_day >= COMPANIES_A_DAY {
        COMPANIES_A_DAY_CONFLICT
    } else {
        return Ok(());
    };
    Err(RepositoryError::Conflict(reached.to_string()))
}

#[async_trait]
pub trait CompanyRepository: Send + Sync {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<Company>, RepositoryError>;

    async fn find_any(&self, id: Uuid) -> Result<Option<Company>, RepositoryError>;

    async fn find_by_purge_request(
        &self,
        purge_request_id: Uuid,
    ) -> Result<Option<Company>, RepositoryError>;

    /// `false`, with nothing written, when who asks for the purge already asked for
    /// `PURGE_REQUESTS_A_DAY` in the last 24 hours.
    async fn save_purge_request(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;

    async fn list_by_member(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError>;

    async fn list_removed_owned_by(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError>;

    async fn list_with_user(&self, user_id: Uuid) -> Result<Vec<Company>, RepositoryError>;

    async fn list_due_purge_company_ids(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    /// `Conflict(COMPANIES_A_DAY_CONFLICT)` or `Conflict(COMPANIES_IN_ALL_CONFLICT)` when the person
    /// who creates it (its first member) reached a limit of `check_created`, asked first;
    /// `Conflict(COMPANY_DOCUMENT_CONFLICT)` when a company not removed has its document.
    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn save_with_inbox(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;
}
