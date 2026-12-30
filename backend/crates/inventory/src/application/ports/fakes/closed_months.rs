use std::collections::BTreeSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::ports::closed_months::ClosedMonths;

#[derive(Default)]
pub struct FakeClosedMonths {
    closed: Mutex<BTreeSet<(Uuid, NaiveDate)>>,
}

impl FakeClosedMonths {
    pub fn close(&self, company_id: Uuid, month: NaiveDate) {
        self.closed.lock().unwrap().insert((company_id, month));
    }

    pub fn reopen(&self, company_id: Uuid, month: NaiveDate) {
        self.closed.lock().unwrap().remove(&(company_id, month));
    }
}

#[async_trait]
impl ClosedMonths for FakeClosedMonths {
    async fn closed(
        &self,
        company_id: Uuid,
        months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
        let closed = self.closed.lock().unwrap();
        Ok(months
            .iter()
            .copied()
            .filter(|month| closed.contains(&(company_id, *month)))
            .collect())
    }
}
