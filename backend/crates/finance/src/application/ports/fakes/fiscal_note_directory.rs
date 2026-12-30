use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::fiscal_note_directory::{FiscalNoteDirectory, FiscalNoteRef};

#[derive(Default)]
pub struct FakeFiscalNoteDirectory {
    notes: Mutex<HashMap<(Uuid, String), FiscalNoteRef>>,
    sales: Mutex<HashSet<(Uuid, Uuid)>>,
}

impl FakeFiscalNoteDirectory {
    pub fn insert(&self, company_id: Uuid, access_key: &str, note: FiscalNoteRef) {
        self.notes
            .lock()
            .unwrap()
            .insert((company_id, access_key.to_string()), note);
    }

    pub fn issue_for_sale(&self, company_id: Uuid, sale_id: Uuid) {
        self.sales.lock().unwrap().insert((company_id, sale_id));
    }
}

#[async_trait]
impl FiscalNoteDirectory for FakeFiscalNoteDirectory {
    async fn by_access_key(
        &self,
        company_id: Uuid,
        access_key: &str,
    ) -> Result<Option<FiscalNoteRef>, UseCaseError> {
        Ok(self
            .notes
            .lock()
            .unwrap()
            .get(&(company_id, access_key.to_string()))
            .cloned())
    }

    async fn sale_has_note(&self, company_id: Uuid, sale_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.sales.lock().unwrap().contains(&(company_id, sale_id)))
    }
}
