use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{
    DirectoryCategory, DirectoryCategoryKind, DirectorySalaryPayment, FinanceDirectory,
};

#[derive(Default, Clone)]
pub struct FakeFinanceDirectory {
    categories: HashMap<(Uuid, Uuid), DirectoryCategory>,
    payments: HashMap<(Uuid, Uuid), DirectorySalaryPayment>,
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
