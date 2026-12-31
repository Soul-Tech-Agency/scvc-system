pub mod closed_months;

use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::company_directory::CompanyDirectory;
use super::employee_directory::{DirectoryEmployee, EmployeeDirectory};
use super::farming_directory::{DirectoryField, FarmingDirectory};
use super::finance_directory::{FinanceDirectory, FinancePayment, FinanceTitle};
use super::partner_directory::{DirectoryPartner, PartnerDirectory};

#[derive(Default, Clone)]
pub struct FakeDirectories {
    companies: HashMap<Uuid, CompanyKind>,
    employees: HashMap<(Uuid, Uuid), DirectoryEmployee>,
    fields: HashMap<(Uuid, Uuid), DirectoryField>,
    partners: HashMap<Uuid, Vec<DirectoryPartner>>,
    cost_center_uses: HashMap<(Uuid, Uuid), i64>,
    titles: HashMap<Uuid, Vec<FinanceTitle>>,
    payments: HashMap<Uuid, Vec<FinancePayment>>,
}

impl FakeDirectories {
    pub fn company(mut self, company_id: Uuid, kind: CompanyKind) -> Self {
        self.companies.insert(company_id, kind);
        self
    }

    pub fn employee(self, company_id: Uuid, id: Uuid, partner_id: Uuid) -> Self {
        self.employee_record(
            company_id,
            DirectoryEmployee {
                id,
                partner_id,
                registered: true,
                job_title: "Tratorista".to_string(),
                admitted_on: "2020-01-01".parse().unwrap_or_default(),
                terminated_on: None,
                cost_center_id: None,
            },
        )
    }

    pub fn employee_record(mut self, company_id: Uuid, employee: DirectoryEmployee) -> Self {
        self.employees.insert((company_id, employee.id), employee);
        self
    }

    pub fn without_employee(mut self, company_id: Uuid, id: Uuid) -> Self {
        self.employees.remove(&(company_id, id));
        self
    }

    pub fn employee_of(&self, company_id: Uuid, id: Uuid) -> Option<DirectoryEmployee> {
        self.employees.get(&(company_id, id)).cloned()
    }

    pub fn without_partner(mut self, company_id: Uuid, id: Uuid) -> Self {
        if let Some(partners) = self.partners.get_mut(&company_id) {
            partners.retain(|partner| partner.id != id);
        }
        self
    }

    pub fn partner(mut self, company_id: Uuid, id: Uuid, document: &str, name: &str) -> Self {
        self.partners
            .entry(company_id)
            .or_default()
            .push(DirectoryPartner {
                id,
                document: document.to_string(),
                name: name.to_string(),
            });
        self
    }

    pub fn title(mut self, company_id: Uuid, title: FinanceTitle) -> Self {
        self.titles.entry(company_id).or_default().push(title);
        self
    }

    pub fn payment(mut self, company_id: Uuid, payment: FinancePayment) -> Self {
        self.payments.entry(company_id).or_default().push(payment);
        self
    }

    pub fn cost_center_uses(mut self, company_id: Uuid, cost_center_id: Uuid, count: i64) -> Self {
        self.cost_center_uses
            .insert((company_id, cost_center_id), count);
        self
    }

    pub fn field(mut self, company_id: Uuid, id: Uuid, name: &str) -> Self {
        self.fields.insert(
            (company_id, id),
            DirectoryField {
                id,
                name: name.to_string(),
            },
        );
        self
    }
}

#[async_trait]
impl CompanyDirectory for FakeDirectories {
    async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, UseCaseError> {
        Ok(self.companies.get(&company_id).copied())
    }
}

#[async_trait]
impl EmployeeDirectory for FakeDirectories {
    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DirectoryEmployee>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| self.employees.get(&(company_id, *id)).cloned())
            .collect())
    }

    async fn all(&self, company_id: Uuid) -> Result<Vec<DirectoryEmployee>, UseCaseError> {
        let mut employees: Vec<DirectoryEmployee> = self
            .employees
            .iter()
            .filter(|((company, _), _)| *company == company_id)
            .map(|(_, employee)| employee.clone())
            .collect();
        employees.sort_by_key(|employee| employee.id);
        Ok(employees)
    }

    async fn count_with_cost_center(
        &self,
        company_id: Uuid,
        cost_center_id: Uuid,
    ) -> Result<i64, UseCaseError> {
        Ok(self
            .cost_center_uses
            .get(&(company_id, cost_center_id))
            .copied()
            .unwrap_or(0))
    }
}

#[async_trait]
impl FarmingDirectory for FakeDirectories {
    async fn find_field(
        &self,
        company_id: Uuid,
        field_id: Uuid,
    ) -> Result<Option<DirectoryField>, UseCaseError> {
        Ok(self.fields.get(&(company_id, field_id)).cloned())
    }
}

#[async_trait]
impl PartnerDirectory for FakeDirectories {
    async fn find_by_documents(
        &self,
        company_id: Uuid,
        documents: &[String],
    ) -> Result<Vec<DirectoryPartner>, UseCaseError> {
        Ok(self
            .partners
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|partner| documents.contains(&partner.document))
            .cloned()
            .collect())
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(self
            .partners
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|partner| ids.contains(&partner.id))
            .map(|partner| (partner.id, partner.name.clone()))
            .collect())
    }

    async fn company_names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(self
            .partners
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|partner| ids.contains(&partner.id) && partner.document.len() == 14)
            .map(|partner| (partner.id, partner.name.clone()))
            .collect())
    }
}

#[async_trait]
impl FinanceDirectory for FakeDirectories {
    async fn titles_by_ids(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<FinanceTitle>, UseCaseError> {
        Ok(self
            .titles
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|title| ids.contains(&title.id))
            .cloned()
            .collect())
    }

    async fn employee_payments(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from_month: chrono::NaiveDate,
        to_month: chrono::NaiveDate,
    ) -> Result<Vec<FinancePayment>, UseCaseError> {
        Ok(self
            .payments
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|payment| {
                partner_ids.contains(&payment.partner_id)
                    && payment.reference_month >= from_month
                    && payment.reference_month <= to_month
            })
            .cloned()
            .collect())
    }

    async fn unlinked_payroll_titles(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    ) -> Result<Vec<FinanceTitle>, UseCaseError> {
        Ok(self
            .titles
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|title| {
                title.category_is_payroll
                    && title
                        .payee_partner_id
                        .is_some_and(|partner| partner_ids.contains(&partner))
                    && title.due_on >= from
                    && title.due_on <= to
            })
            .cloned()
            .collect())
    }

    async fn payroll_payables(
        &self,
        company_id: Uuid,
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    ) -> Result<Vec<FinanceTitle>, UseCaseError> {
        let paid = |partner: Uuid| {
            self.payments
                .get(&company_id)
                .into_iter()
                .flatten()
                .any(|payment| payment.partner_id == partner)
        };
        Ok(self
            .titles
            .get(&company_id)
            .into_iter()
            .flatten()
            .filter(|title| {
                title.category_is_payroll
                    && !title.removed
                    && title.due_on >= from
                    && title.due_on <= to
                    && !title.payee_partner_id.is_some_and(paid)
            })
            .cloned()
            .collect())
    }
}
