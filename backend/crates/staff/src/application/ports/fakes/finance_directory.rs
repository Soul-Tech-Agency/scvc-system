use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{
    DirectoryCategory, DirectoryCategoryKind, DirectoryPaidSalary, DirectorySalaryPayment,
    FinanceDirectory,
};

#[derive(Default, Clone)]
pub struct FakeFinanceDirectory {
    categories: HashMap<(Uuid, Uuid), DirectoryCategory>,
    payments: HashMap<(Uuid, Uuid), DirectorySalaryPayment>,
    /// (company, partner, reference month) with a registered `Salário` payment.
    paid: HashSet<(Uuid, Uuid, NaiveDate)>,
    /// Registered `Salário` payments for `salary_payments_since`: (company, partner, payment).
    paid_salaries: Vec<(Uuid, Uuid, DirectoryPaidSalary)>,
    /// Counts the `salary_payment_months` calls (a new hire is never checked).
    pub salary_month_calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl FakeFinanceDirectory {
    pub fn category(
        mut self,
        company_id: Uuid,
        id: Uuid,
        name: &str,
        kind: DirectoryCategoryKind,
    ) -> Self {
        self.categories.insert(
            (company_id, id),
            DirectoryCategory {
                name: name.to_string(),
                kind,
            },
        );
        self
    }

    /// A `Registered` `Salário` payment of `partner_id` for `month` (first day). A
    /// canceled one, or another kind (Diária, Adiantamento), is simply not added.
    pub fn salary_paid(mut self, company_id: Uuid, partner_id: Uuid, month: NaiveDate) -> Self {
        self.paid.insert((company_id, partner_id, month));
        self
    }

    /// A registered `Salário` payment of the partner, for `salary_payments_since`.
    pub fn salary_payment(
        mut self,
        company_id: Uuid,
        partner_id: Uuid,
        payment: crate::application::ports::finance_directory::DirectoryPaidSalary,
    ) -> Self {
        self.paid_salaries.push((company_id, partner_id, payment));
        self
    }

    pub fn payment(
        mut self,
        company_id: Uuid,
        launch_id: Uuid,
        payment: DirectorySalaryPayment,
    ) -> Self {
        self.payments.insert((company_id, launch_id), payment);
        self
    }
}

#[async_trait]
impl FinanceDirectory for FakeFinanceDirectory {
    async fn categories(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryCategory>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.categories
                    .get(&(company_id, *id))
                    .map(|category| (*id, category.clone()))
            })
            .collect())
    }

    async fn salary_payment_months(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        months: &[NaiveDate],
    ) -> Result<HashSet<(Uuid, NaiveDate)>, UseCaseError> {
        self.salary_month_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(partner_ids
            .iter()
            .flat_map(|partner| months.iter().map(move |month| (*partner, *month)))
            .filter(|(partner, month)| self.paid.contains(&(company_id, *partner, *month)))
            .collect())
    }

    async fn salary_payments_since(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        from_reference_month: NaiveDate,
    ) -> Result<Vec<DirectoryPaidSalary>, UseCaseError> {
        let mut found: Vec<DirectoryPaidSalary> = self
            .paid_salaries
            .iter()
            .filter(|(company, partner, payment)| {
                *company == company_id
                    && *partner == partner_id
                    && payment.reference_month >= from_reference_month
            })
            .map(|(_, _, payment)| payment.clone())
            .collect();
        found.sort_by_key(|payment| payment.reference_month);
        Ok(found)
    }

    async fn salary_payments(
        &self,
        company_id: Uuid,
        launch_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectorySalaryPayment>, UseCaseError> {
        Ok(launch_ids
            .iter()
            .filter_map(|id| {
                self.payments
                    .get(&(company_id, *id))
                    .map(|payment| (*id, payment.clone()))
            })
            .collect())
    }
}
