use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::company_directory::CompanyDirectory;
use super::employee_directory::{DirectoryEmployee, EmployeeDirectory};
use super::farming_directory::{DirectoryField, FarmingDirectory};

#[derive(Default, Clone)]
pub struct FakeDirectories {
    companies: HashMap<Uuid, CompanyKind>,
    employees: HashMap<(Uuid, Uuid), DirectoryEmployee>,
    fields: HashMap<(Uuid, Uuid), DirectoryField>,
}

impl FakeDirectories {
    pub fn company(mut self, company_id: Uuid, kind: CompanyKind) -> Self {
        self.companies.insert(company_id, kind);
        self
    }

    pub fn employee(mut self, company_id: Uuid, id: Uuid, partner_id: Uuid) -> Self {
        self.employees
            .insert((company_id, id), DirectoryEmployee { id, partner_id });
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
            .filter_map(|id| self.employees.get(&(company_id, *id)).copied())
            .collect())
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
