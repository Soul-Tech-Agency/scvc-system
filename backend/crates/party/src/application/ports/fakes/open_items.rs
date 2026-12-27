use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinanceDirectory, PartnerOpenItems};
use crate::application::ports::partner_purge_guard::PartnerPurgeGuard;
use crate::application::ports::stock_directory::StockDirectory;

#[derive(Default)]
pub struct FakeOpenItems {
    pub balance: bool,
    pub title: bool,
    pub contract: bool,
    pub clean_checks: usize,
    pub asked: Mutex<Vec<(Uuid, Uuid)>>,
}

impl FakeOpenItems {
    pub fn guard(self: &Arc<Self>) -> PartnerPurgeGuard {
        PartnerPurgeGuard::new(self.clone(), self.clone())
    }

    pub fn asked(&self) -> Vec<(Uuid, Uuid)> {
        self.asked.lock().unwrap().clone()
    }

    fn opened(&self) -> bool {
        self.asked.lock().unwrap().len() > self.clean_checks
    }
}

#[async_trait]
impl StockDirectory for FakeOpenItems {
    async fn has_partner_balance(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        self.asked.lock().unwrap().push((company_id, partner_id));
        Ok(self.balance && self.opened())
    }
}

#[async_trait]
impl FinanceDirectory for FakeOpenItems {
    async fn partner_open_items(
        &self,
        _company_id: Uuid,
        _partner_id: Uuid,
    ) -> Result<PartnerOpenItems, UseCaseError> {
        Ok(PartnerOpenItems {
            title: self.title && self.opened(),
            contract: self.contract && self.opened(),
        })
    }
}
