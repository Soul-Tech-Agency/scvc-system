use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::AccessKey;
use uuid::Uuid;

use super::unit_of_work::Changes;
use crate::application::ports::fiscal_note_reader::NotePurchase;
use crate::application::queries::fiscal_note::{MatchQuery, MatchVisibility, OperationMatch};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

/// What `FiscalNoteTitleLock::create` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleFromNote {
    Created,
    /// A live title of the note already existed (a concurrent create, caught by
    /// `titles_fiscal_invoice_key`); nothing was written.
    Existing(Uuid),
}

/// The titles made from a fiscal note's duplicatas (ADR 0018 Decision 9, Amendment 2 L5/L6), and
/// the purchase opened from one (ADR 0060; #184).
#[async_trait]
pub trait FiscalNoteTitleRepository: Send + Sync {
    /// The live (not removed) title made from the note, if any. No lock.
    async fn by_fiscal_invoice(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<Title>, RepositoryError>;

    /// What is already registered with exactly each query's partner and total
    /// (`find_matching_operations`).
    async fn matching(
        &self,
        company_id: Uuid,
        queries: &[MatchQuery],
        visibility: MatchVisibility,
    ) -> Result<Vec<OperationMatch>, RepositoryError>;

    /// The purchase, of grain or of supplies, that uses the note: the one opened from it or, without
    /// one, `linked`, the one it is linked to. A canceled purchase uses no note. No lock.
    async fn purchase_using(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<NotePurchase>,
    ) -> Result<Option<NotePurchase>, RepositoryError>;

    /// Opens a transaction holding the keys of `periods` and then the note's `nfe-title:` advisory
    /// lock, as fiscal's link (`PATCH /invoices/{id}`) takes them before reading finance
    /// (Amendment 2 L6). Dropping the lock without `create` or `commit` rolls it back.
    async fn lock(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        periods: &[PeriodTouch],
    ) -> Result<Box<dyn FiscalNoteTitleLock>, RepositoryError>;
}

#[async_trait]
pub trait FiscalNoteTitleLock: Send {
    /// The live title of the note, read under the lock.
    async fn live_title(&mut self) -> Result<Option<Uuid>, RepositoryError>;

    /// The locks of a sale's notes, by their keys, because one may not be in the system yet. Taken
    /// after the note's own and before any row: who holds them waits for no note.
    async fn hold_sales(&mut self, keys: &[AccessKey]) -> Result<(), RepositoryError>;

    /// `FiscalNoteTitleRepository::purchase_using`, read under the lock.
    async fn purchase_using(
        &mut self,
        invoice_id: Uuid,
        linked: Option<NotePurchase>,
    ) -> Result<Option<NotePurchase>, RepositoryError>;

    /// Writes the title with its installments and its audit, and commits. `PeriodClosed` when one
    /// of `periods` is a closed month, read under its key.
    async fn create(
        self: Box<Self>,
        title: &Title,
        periods: &[PeriodTouch],
        action: &ActionPerformed,
    ) -> Result<TitleFromNote, RepositoryError>;

    /// `UnitOfWork::commit`, in the transaction that holds the lock.
    async fn commit(self: Box<Self>, changes: Changes) -> Result<bool, RepositoryError>;
}
