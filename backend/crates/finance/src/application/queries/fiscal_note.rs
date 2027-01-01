//! What fiscal reads of finance for received notes (ADR 0018 Decisions 7 and 9), through
//! `app`'s `FinanceDirectory` adapter.
use chrono::NaiveDate;
use shared_kernel::nfe::CompanyRole;
use uuid::Uuid;

use super::operation::OperationKind;

/// At most this many operations answer one query.
pub const MAX_MATCHES: usize = 20;

/// One note looking for its operation: the partner, the note's total, and who the company is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchQuery {
    pub partner_id: Uuid,
    pub total: i64,
    pub role: CompanyRole,
    /// The note's date: the closest operations come first.
    pub issued_on: NaiveDate,
}

/// What the caller may see (ADR 0018 Amendment 1 M3): manual titles need `title:read`, payroll
/// ones also `payroll:read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchVisibility {
    pub titles: bool,
    pub payroll: bool,
}

/// An operation for exactly a query's partner and total; `query` is its index in the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationMatch {
    pub query: usize,
    pub kind: OperationKind,
    pub id: Uuid,
    pub date: NaiveDate,
    pub label: String,
}

/// The live title made from a note's duplicatas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalNoteTitle {
    pub id: Uuid,
    /// `payable` or `receivable`.
    pub kind: String,
    pub description: String,
    /// A payroll title (`finance.payroll_titles`).
    pub payroll: bool,
}

/// The purchase, of grain or of supplies, a received note has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalNotePurchase {
    pub id: Uuid,
    pub purchased_on: NaiveDate,
    /// `pending`, `priced` (of supplies, `registered`), `canceled` or `reverted`.
    pub status: String,
    pub opened_from_note: bool,
}
