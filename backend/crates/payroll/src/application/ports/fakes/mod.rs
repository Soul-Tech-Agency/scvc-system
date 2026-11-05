use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::company_directory::CompanyDirectory;
use super::employee_directory::{DirectoryEmployee, EmployeeDirectory};
use super::farming_directory::{DirectoryField, FarmingDirectory};
use super::partner_directory::{DirectoryPartner, PartnerDirectory};

#[derive(Default, Clone)]
pub struct FakeDirectories {
    companies: HashMap<Uuid, CompanyKind>,
    employees: HashMap<(Uuid, Uuid), DirectoryEmployee>,
    fields: HashMap<(Uuid, Uuid), DirectoryField>,
    partners: HashMap<Uuid, Vec<DirectoryPartner>>,
    cost_center_uses: HashMap<(Uuid, Uuid), i64>,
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
            },
        )
    }

    pub fn employee_record(mut self, company_id: Uuid, employee: DirectoryEmployee) -> Self {
        self.employees.insert((company_id, employee.id), employee);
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
}
