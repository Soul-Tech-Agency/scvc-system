use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinanceDirectory, SaleInfo};
use crate::enterprise::value_objects::invoice::OperationKind;

#[derive(Default)]
pub struct FakeFinanceDirectory {
    sales: Mutex<Vec<(Uuid, SaleInfo)>>,
    operations: Vec<(Uuid, OperationKind, Uuid)>,
}

impl FakeFinanceDirectory {
    pub fn with_sale(self, company_id: Uuid, sale: SaleInfo) -> Self {
        self.sales.lock().unwrap().push((company_id, sale));
        self
    }

    pub fn with_operation(mut self, company_id: Uuid, kind: OperationKind, id: Uuid) -> Self {
        self.operations.push((company_id, kind, id));
        self
    }
}

#[async_trait]
impl FinanceDirectory for FakeFinanceDirectory {
    async fn sales(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<SaleInfo>, UseCaseError> {
        Ok(self
            .sales
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, sale)| *company == company_id && ids.contains(&sale.id))
            .map(|(_, sale)| sale.clone())
            .collect())
    }

    async fn operation_ids(
        &self,
        company_id: Uuid,
        kind: OperationKind,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let sales = self.sales(company_id, ids).await?;
        Ok(self
            .operations
            .iter()
            .filter(|(company, stored_kind, id)| {
                *company == company_id && *stored_kind == kind && ids.contains(id)
            })
            .map(|(_, _, id)| *id)
            .chain(
                sales
                    .into_iter()
                    .filter(|_| kind == OperationKind::Sale)
                    .map(|sale| sale.id),
            )
            .collect())
    }
}
