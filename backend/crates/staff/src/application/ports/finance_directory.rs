use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectoryCategoryKind {
    Expense,
    Income,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryCategory {
    pub name: String,
    pub kind: DirectoryCategoryKind,
}

/// The payment and payable `finance` created for one launch (ADR 0015, Decision 13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectorySalaryPayment {
    pub employee_payment_id: Uuid,
    /// `registered` or `canceled` (a clerk may cancel a launched payment, AC-24).
    pub payment_status: String,
    pub title_id: Option<Uuid>,
    /// As finance's titles: `open`, `partial`, `settled`; `None` once the payable is removed.
    pub title_status: Option<String>,
    pub open_amount: Option<i64>,
    pub title_next_due_on: Option<NaiveDate>,
    pub title_overdue: Option<bool>,
}

/// One registered `Salário` payment of an employee: manual, or the scheduled salary's own
/// launch (#74 S3, `finance::find_salary_payments_since`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryPaidSalary {
    pub reference_month: NaiveDate,
    /// `scheduled_salary`, or another origin for a payment a clerk registered.
    pub origin: String,
    pub amount: i64,
    /// Whether the payable has any settlement, partial included.
    pub has_settlement: bool,
}

/// Reads from `finance`; `app` implements it (S4).
#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    /// The categories of the company among `ids` that exist and aren't removed.
    async fn categories(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryCategory>, UseCaseError>;

    /// The (partner, reference month) pairs among `partner_ids` × `months` (first days)
    /// that have a `Registered` (not canceled) payment of kind `Salário`, of any origin
    /// (Erratum 4, E4-1). `app` implements it with `finance::find_salary_payment_months`.
    async fn salary_payment_months(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        months: &[NaiveDate],
    ) -> Result<HashSet<(Uuid, NaiveDate)>, UseCaseError>;

    /// The registered `Salário` payments of the partner from the reference month
    /// `from_reference_month` on (first day), of any origin, oldest first; canceled payments and
    /// other kinds are left out (#74 S3, AC-47).
    async fn salary_payments_since(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        from_reference_month: NaiveDate,
    ) -> Result<Vec<DirectoryPaidSalary>, UseCaseError>;

    /// The scheduled-salary payments of the company among `launch_ids`, by launch id.
    async fn salary_payments(
        &self,
        company_id: Uuid,
        launch_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectorySalaryPayment>, UseCaseError>;
}
