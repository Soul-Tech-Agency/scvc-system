use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_origin_kind::EmployeePaymentOriginKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmployeePaymentFilter {
    pub employee_id: Option<Uuid>,
    pub kind: Option<EmployeePaymentKind>,
    pub status: Option<EmployeePaymentStatus>,
    pub from_month: Option<NaiveDate>,
    pub to_month: Option<NaiveDate>,
    pub origin: Option<EmployeePaymentOriginKind>,
}

impl EmployeePaymentFilter {
    pub fn matches(&self, payment: &EmployeePayment) -> bool {
        self.employee_id
            .is_none_or(|id| payment.employee_id() == id)
            && self.kind.is_none_or(|kind| payment.kind() == kind)
            && self.status.is_none_or(|status| payment.status() == status)
            && self
                .from_month
                .is_none_or(|from| payment.reference_month() >= from)
            && self
                .to_month
                .is_none_or(|to| payment.reference_month() <= to)
            && self
                .origin
                .is_none_or(|origin| payment.origin().kind() == origin)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeePaymentPage {
    pub items: Vec<EmployeePayment>,
    pub total: i64,
    pub amount: i64,
    /// The employees with a filtered advance that goes on to other months and wasn't taken in full.
    pub waiting_employees: Vec<Uuid>,
}

#[derive(Debug, Clone, Default)]
pub struct SalaryHistory {
    pub registered: Vec<EmployeePayment>,
    /// The first month with an automatic salary, canceled ones included.
    pub first_launched: Option<NaiveDate>,
}

#[async_trait]
pub trait EmployeePaymentRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<EmployeePayment>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &EmployeePaymentFilter,
        page: &PageRequest,
    ) -> Result<EmployeePaymentPage, RepositoryError>;

    /// The company's payments created by the system for these scheduled-salary launches
    /// (`origin = scheduled_salary` and `origin_id`), canceled ones included. Another origin
    /// carrying the same id is never returned (QA Security I-1).
    async fn find_scheduled_salary_payments(
        &self,
        company_id: Uuid,
        launch_ids: &[Uuid],
    ) -> Result<Vec<EmployeePayment>, RepositoryError>;

    async fn registered_between(
        &self,
        company_id: Uuid,
        from_month: NaiveDate,
        to_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError>;

    /// The registered Salário payments, of any origin, and advances of one employee and reference
    /// month.
    async fn registered_salary_month(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        reference_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError>;

    /// The same, for `first_month` and every later month.
    async fn registered_salary_months_from(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        first_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError>;

    /// Every registered Salário payment, of any origin, and advance of one employee, by id.
    async fn salary_history(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SalaryHistory, RepositoryError>;

    /// Of each of these employees with an advance that goes on to other months: every Salário, of any
    /// origin, and every such advance, canceled ones included, by month and registration.
    async fn carry_payments(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<EmployeePayment>, RepositoryError>;

    async fn repeating_salary_lines(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<RepeatingSalaryLines>, RepositoryError>;

    /// For each registered scheduled salary among `salary_ids`, the sum of the registered
    /// advances of its month taken off no registered salary; absent when there is none.
    async fn undeducted_advances(
        &self,
        company_id: Uuid,
        salary_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError>;
}
