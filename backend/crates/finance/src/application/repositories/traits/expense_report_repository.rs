use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

/// The sums of one date range for one expense category, payroll flag and payee (ADR 0020
/// Decision 7, Delta 3). Removed titles, settlements, installments' titles and transactions are
/// already left out; `payroll` is the single payroll definition (ADR 0016 Decision 9) for a
/// title, and the category's `is_payroll` for a manual transaction (Decision 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpenseLine {
    pub category_id: Uuid,
    pub payroll: bool,
    /// The title's payee; `None` for a manual transaction (Decision 8).
    pub payee_id: Option<Uuid>,
    pub paid: i64,
    pub offset_paid: i64,
    /// The part of `paid` settled by an encontro de contas; never in `offset_paid`.
    pub encontro_paid: i64,
    /// ADR 0053 D9: the part of `paid` that went on someone else's card and is not paid back;
    /// never in `offset_paid`.
    pub paid_by_other: i64,
    pub due: i64,
    /// #140 A14: the live `creditor_forgave` settlements, never in `paid`.
    pub forgiven: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpenseRange {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[async_trait]
pub trait ExpenseReportRepository: Send + Sync {
    /// One scan per statement over `range` only (D3-3): settlements and manual transactions
    /// for `paid`, and installments for `due` when `with_due`.
    async fn sums(
        &self,
        company_id: Uuid,
        range: ExpenseRange,
        with_due: bool,
    ) -> Result<Vec<ExpenseLine>, RepositoryError>;
}
