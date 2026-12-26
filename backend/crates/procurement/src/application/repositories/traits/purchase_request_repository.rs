use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::QuoteFile;
use crate::enterprise::value_objects::request_number::RequestNumber;
use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

pub type Audit<'a> = dyn Fn(&PurchaseRequest) -> ActionPerformed + Send + Sync + 'a;

pub type FilesAudit<'a> = dyn Fn(&[QuoteFile]) -> ActionPerformed + Send + Sync + 'a;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestSearch {
    pub text: String,
    pub number: Option<RequestNumber>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurchaseRequestFilter {
    pub statuses: Vec<PurchaseRequestStatus>,
    pub pending_expense: Option<bool>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub requested_by: Option<String>,
    pub product_id: Option<Uuid>,
    pub search: Option<RequestSearch>,
}

#[async_trait]
pub trait PurchaseRequestRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PurchaseRequest>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseRequestFilter,
        page: &PageRequest,
    ) -> Result<Page<PurchaseRequest>, RepositoryError>;

    async fn list_of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        filter: &PurchaseRequestFilter,
        page: &PageRequest,
    ) -> Result<Page<PurchaseRequest>, RepositoryError>;

    async fn register(
        &self,
        request: &PurchaseRequest,
        task_limit: Option<i64>,
        audit: &Audit<'_>,
    ) -> Result<Option<PurchaseRequest>, RepositoryError>;

    /// `register`, claiming the attempt first.
    async fn register_attempt(
        &self,
        request: &PurchaseRequest,
        task_limit: Option<i64>,
        audit: &Audit<'_>,
        attempt: &Attempt,
    ) -> Result<Option<PurchaseRequest>, RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    async fn save(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    /// `save` of a request with the new quote, claiming the attempt first.
    async fn save_attempt(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        attempt: &Attempt,
        quote_id: Uuid,
    ) -> Result<(), RepositoryError>;

    /// Saves the request already without the quote and deletes the rows of its files in the same
    /// transaction. Answers the files whose objects are still stored, for the caller to delete.
    async fn save_without_quote(
        &self,
        request: &PurchaseRequest,
        quote_id: Uuid,
        audit: &FilesAudit<'_>,
    ) -> Result<Vec<QuoteFile>, RepositoryError>;

    async fn save_received(
        &self,
        request: &PurchaseRequest,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn receive(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;

    async fn store_names(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        limit: i64,
    ) -> Result<Vec<String>, RepositoryError>;

    async fn person_names(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        limit: i64,
    ) -> Result<Vec<String>, RepositoryError>;
}
