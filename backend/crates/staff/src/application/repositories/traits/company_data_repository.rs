use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, RepositoryError};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyDataCounts {
    pub employees: i64,
    pub time_punches: i64,
    pub time_punch_adjustments: i64,
    pub time_sheet_closings: i64,
    pub employee_salaries: i64,
    pub salary_launches: i64,
    pub write_idempotency: i64,
    pub time_clock_invitations: i64,
    pub work_schedules: i64,
    pub absences: i64,
}

impl CompanyDataCounts {
    pub fn is_empty(&self) -> bool {
        self.employees == 0
            && self.time_punches == 0
            && self.time_punch_adjustments == 0
            && self.time_sheet_closings == 0
            && self.employee_salaries == 0
            && self.salary_launches == 0
            && self.write_idempotency == 0
            && self.time_clock_invitations == 0
            && self.work_schedules == 0
            && self.absences == 0
    }
}

#[async_trait]
pub trait CompanyDataRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn count_partner_employees(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<i64, RepositoryError>;

    /// Locks the partner's employees, withdraws their live salary launches (CR L2), deletes
    /// their terms, and clears their personal texts.
    async fn clear_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
