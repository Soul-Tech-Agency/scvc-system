use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinanceTitle {
    pub id: Uuid,
    pub total: i64,
    pub category_is_payroll: bool,
    pub payee_partner_id: Option<Uuid>,
    pub due_on: NaiveDate,
    pub removed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentKind {
    Salary,
    ThirteenthSalary,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinancePayment {
    pub id: Uuid,
    pub partner_id: Uuid,
    pub kind: PaymentKind,
    pub reference_month: NaiveDate,
    pub amount: i64,
    pub paid: i64,
    pub due_on: NaiveDate,
    pub canceled: bool,
    pub adjustment_of: Option<Uuid>,
}

#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    async fn titles_by_ids(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<FinanceTitle>, UseCaseError>;

    async fn employee_payments(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from_month: NaiveDate,
        to_month: NaiveDate,
    ) -> Result<Vec<FinancePayment>, UseCaseError>;

    async fn unlinked_payroll_titles(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<FinanceTitle>, UseCaseError>;

    /// The bills of a payroll category due in the window whose payee isn't paid through the
    /// employees' payments: the ones a guide can be (FOL F13).
    async fn payroll_payables(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<FinanceTitle>, UseCaseError>;
}
