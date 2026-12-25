use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::QuoteFile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    Saved,
    /// The quote already has the same bytes in this file, which isn't removed.
    Same(QuoteFile),
    /// The quote already has `MAX_FILES`.
    Full,
}

#[derive(Debug, Clone, Copy)]
pub struct Removal {
    pub removed_by: Uuid,
    pub removed_at: DateTime<Utc>,
}

/// Every write takes the lock of the request's row first, as the request's own writes do.
#[async_trait]
pub trait QuoteFileRepository: Send + Sync {
    /// The files not removed, in the order they were sent.
    async fn of_quote(
        &self,
        company_id: Uuid,
        quote_id: Uuid,
    ) -> Result<Vec<QuoteFile>, RepositoryError>;

    /// Waits for an `add` of the same request still in flight.
    async fn is_saved(&self, request_id: Uuid, file: &QuoteFile) -> Result<bool, RepositoryError>;

    /// A conflict when the quote is gone or the request was canceled meanwhile. The same bytes are
    /// looked for before the count.
    async fn add(
        &self,
        request_id: Uuid,
        file: &QuoteFile,
        action: ActionPerformed,
    ) -> Result<Added, RepositoryError>;

    /// `false` when it was already removed; a conflict when the request's status changed since it
    /// was read, because the status decides who may remove.
    async fn mark_removed(
        &self,
        request: &PurchaseRequest,
        file: &QuoteFile,
        removal: Removal,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
