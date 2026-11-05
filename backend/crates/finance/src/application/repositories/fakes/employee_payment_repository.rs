use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::employee_payment_repository::{
    EmployeePaymentFilter, EmployeePaymentPage, EmployeePaymentRepository,
};
use crate::enterprise::entities::employee_payment::EmployeePayment;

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
        let listed = paginate(payments, page);
        Ok(EmployeePaymentPage {
            items: listed.items,
            total: listed.total,
            amount,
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
                    && payment
                        .origin()
                        .id()
                        .is_some_and(|id| launch_ids.contains(&id))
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
}
