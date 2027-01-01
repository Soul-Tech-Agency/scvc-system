use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SalaryToLaunch {
    pub amount: i64,
    pub due_on: NaiveDate,
    pub category_id: Uuid,
}

/// The automatic salaries still to come, which `staff` decides.
#[async_trait]
pub trait SalaryLaunchDirectory: Send + Sync {
    /// The salary of `month` (its first day, a reference month) of this partner will be launched by
    /// itself: an employee of the company, not removed, with a salary in his record, a month neither
    /// before the first one it launches nor after the one of his termination, and not stopped.
    async fn will_launch(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        month: NaiveDate,
    ) -> Result<bool, UseCaseError>;

    /// The salary of `month` still to be launched, as `staff` would ask it now: the amount of that
    /// month, before the lines and the advances. `None` also when it was launched already, even if
    /// its payment was canceled since.
    async fn salary_to_launch(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<SalaryToLaunch>, UseCaseError>;
}
