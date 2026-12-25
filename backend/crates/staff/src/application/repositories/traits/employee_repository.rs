use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFilter {
    Active,
    Terminated,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmployeeFilter {
    pub status: StatusFilter,
    pub kind: Option<EmploymentKind>,
    pub partner_id: Option<Uuid>,
    pub today: NaiveDate,
}

#[async_trait]
pub trait EmployeeRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, RepositoryError>;

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, RepositoryError>;

    async fn find_current_by_user(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        today: NaiveDate,
    ) -> Result<Option<Employee>, RepositoryError>;

    async fn find_upcoming_by_user(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        today: NaiveDate,
    ) -> Result<Option<Employee>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &EmployeeFilter,
        page: &PageRequest,
    ) -> Result<Page<Employee>, RepositoryError>;

    async fn all(&self, company_id: Uuid) -> Result<Vec<Employee>, RepositoryError>;

    async fn of_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<Employee>, RepositoryError>;

    async fn account_in_use(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        except: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// Of `ids`, the terminated records whose account keeps the access through another record of
    /// the company, not removed and not ended on `today`.
    async fn keeping_access(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashSet<Uuid>, RepositoryError>;

    /// Without the salary ledger: test seeding only (writes go through
    /// `SalaryLedgerRepository`).
    #[cfg(test)]
    async fn register(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    #[cfg(test)]
    async fn save(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
