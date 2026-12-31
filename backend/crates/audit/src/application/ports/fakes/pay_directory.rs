use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::pay_directory::PayDirectory;

#[derive(Default)]
pub struct FakePayDirectory {
    pay: HashSet<(Uuid, Uuid)>,
    gone: HashSet<Uuid>,
    calls: Mutex<usize>,
}

impl FakePayDirectory {
    pub fn with_pay(mut self, company_id: Uuid, id: Uuid) -> Self {
        self.pay.insert((company_id, id));
        self
    }

    pub fn without_bill(mut self, id: Uuid) -> Self {
        self.gone.insert(id);
        self
    }

    pub fn calls(&self) -> usize {
        *self.calls.lock().unwrap()
    }
}

#[async_trait]
impl PayDirectory for FakePayDirectory {
    async fn pay_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        bills: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        *self.calls.lock().unwrap() += 1;
        Ok(ids
            .iter()
            .filter(|id| self.pay.contains(&(company_id, **id)))
            .chain(bills.iter().filter(|id| self.gone.contains(id)))
            .copied()
            .collect())
    }
}
