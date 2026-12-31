use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::employee_payment_repository::{
    EmployeePaymentFilter, EmployeePaymentPage, EmployeePaymentRepository, SalaryHistory,
};
use crate::application::usecases::employee_payment::salary_advances::undeducted;
use crate::enterprise::entities::employee_payment::{EmployeePayment, EmployeePaymentOrigin};
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;

#[async_trait]
impl EmployeePaymentRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<EmployeePayment>, RepositoryError> {
        Ok(self
            .state()
            .employee_payments
            .iter()
            .find(|payment| payment.company_id() == company_id && payment.id() == id)
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &EmployeePaymentFilter,
        page: &PageRequest,
    ) -> Result<EmployeePaymentPage, RepositoryError> {
        let mut payments: Vec<EmployeePayment> = self
            .state()
            .employee_payments
            .iter()
            .filter(|payment| payment.company_id() == company_id && filter.matches(payment))
            .cloned()
            .collect();
        payments.sort_by_key(|payment| {
            std::cmp::Reverse((
                payment.reference_month(),
                payment.created_at(),
                payment.id(),
            ))
        });
        let amount = payments
            .iter()
            .filter(|payment| !payment.is_canceled())
            .map(EmployeePayment::amount)
            .sum();
        let waiting_employees = payments
            .iter()
            .filter(|payment| {
                payment.goes_on()
                    && !payment.is_canceled()
                    && payment.amount() > payment.takes().map(|take| take.amount).sum::<i64>()
            })
            .map(EmployeePayment::employee_id)
            .collect();
        let listed = paginate(payments, page);
        Ok(EmployeePaymentPage {
            items: listed.items,
            total: listed.total,
            amount,
            waiting_employees,
        })
    }

    async fn find_scheduled_salary_payments(
        &self,
        company_id: Uuid,
        launch_ids: &[Uuid],
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        Ok(self
            .state()
            .employee_payments
            .iter()
            .filter(|payment| {
                payment.company_id() == company_id
                    && matches!(
                        payment.origin(),
                        EmployeePaymentOrigin::ScheduledSalary(id) if launch_ids.contains(&id)
                    )
            })
            .cloned()
            .collect())
    }

    async fn registered_between(
        &self,
        company_id: Uuid,
        from_month: NaiveDate,
        to_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        Ok(self
            .state()
            .employee_payments
            .iter()
            .filter(|payment| {
                payment.company_id() == company_id
                    && !payment.is_canceled()
                    && (from_month..=to_month).contains(&payment.reference_month())
            })
            .cloned()
            .collect())
    }

    async fn registered_salary_month(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        reference_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        Ok(registered_salary_month(
            &self.state().employee_payments,
            company_id,
            employee_id,
            reference_month,
        ))
    }

    async fn registered_salary_months_from(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        first_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        let state = self.state();
        let months: std::collections::BTreeSet<NaiveDate> = state
            .employee_payments
            .iter()
            .map(EmployeePayment::reference_month)
            .filter(|month| *month >= first_month)
            .collect();
        Ok(months
            .into_iter()
            .flat_map(|month| {
                registered_salary_month(&state.employee_payments, company_id, employee_id, month)
            })
            .collect())
    }

    async fn salary_history(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SalaryHistory, RepositoryError> {
        Ok(salary_history(
            &self.state().employee_payments,
            company_id,
            employee_id,
        ))
    }

    async fn carry_payments(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        let state = self.state();
        let own: Vec<&EmployeePayment> = state
            .employee_payments
            .iter()
            .filter(|payment| {
                payment.company_id() == company_id && employee_ids.contains(&payment.employee_id())
            })
            .collect();
        let mut found: Vec<EmployeePayment> = own
            .iter()
            .filter(|payment| payment.goes_on() || payment.kind() == EmployeePaymentKind::Salary)
            .filter(|payment| {
                own.iter()
                    .any(|other| other.goes_on() && other.employee_id() == payment.employee_id())
            })
            .map(|payment| (*payment).clone())
            .collect();
        found.sort_by_key(|payment| {
            (
                payment.reference_month(),
                payment.created_at(),
                payment.id(),
            )
        });
        Ok(found)
    }

    async fn repeating_salary_lines(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<RepeatingSalaryLines>, RepositoryError> {
        Ok(stored_lines(&self.state(), company_id, employee_id).cloned())
    }

    async fn undeducted_advances(
        &self,
        company_id: Uuid,
        salary_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        let state = self.state();
        Ok(state
            .employee_payments
            .iter()
            .filter(|salary| {
                salary.company_id() == company_id
                    && salary_ids.contains(&salary.id())
                    && salary.is_scheduled_salary()
                    && !salary.is_canceled()
            })
            .filter_map(|salary| {
                let month = registered_salary_month(
                    &state.employee_payments,
                    company_id,
                    salary.employee_id(),
                    salary.reference_month(),
                );
                let total: i64 = undeducted(&month).iter().map(EmployeePayment::amount).sum();
                (total > 0).then_some((salary.id(), total))
            })
            .collect())
    }
}

pub(crate) fn stored_lines(
    state: &State,
    company_id: Uuid,
    employee_id: Uuid,
) -> Option<&RepeatingSalaryLines> {
    state
        .repeating_salary_lines
        .iter()
        .find(|set| set.company_id() == company_id && set.employee_id() == employee_id)
}

pub(crate) fn salary_history(
    payments: &[EmployeePayment],
    company_id: Uuid,
    employee_id: Uuid,
) -> SalaryHistory {
    let own: Vec<&EmployeePayment> = payments
        .iter()
        .filter(|payment| {
            payment.company_id() == company_id && payment.employee_id() == employee_id
        })
        .collect();
    let mut registered: Vec<EmployeePayment> = own
        .iter()
        .filter(|payment| {
            !payment.is_canceled()
                && matches!(
                    payment.kind(),
                    EmployeePaymentKind::Salary | EmployeePaymentKind::Advance
                )
        })
        .map(|payment| (*payment).clone())
        .collect();
    registered.sort_by_key(EmployeePayment::id);
    SalaryHistory {
        registered,
        first_launched: own
            .iter()
            .filter(|payment| payment.is_scheduled_salary())
            .map(|payment| payment.reference_month())
            .min(),
    }
}

pub(crate) fn registered_salary_month(
    payments: &[EmployeePayment],
    company_id: Uuid,
    employee_id: Uuid,
    reference_month: NaiveDate,
) -> Vec<EmployeePayment> {
    let mut found: Vec<EmployeePayment> = payments
        .iter()
        .filter(|payment| {
            payment.company_id() == company_id
                && payment.employee_id() == employee_id
                && payment.reference_month() == reference_month
                && matches!(
                    payment.kind(),
                    EmployeePaymentKind::Salary | EmployeePaymentKind::Advance
                )
                && payment.status() == EmployeePaymentStatus::Registered
        })
        .cloned()
        .collect();
    found.sort_by_key(EmployeePayment::id);
    found
}
