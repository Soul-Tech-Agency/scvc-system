use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::fiscal_note_directory::{
    FiscalNoteDirectory, FiscalNoteRef, SaleNote,
};

#[derive(Default)]
pub struct FakeFiscalNoteDirectory {
    notes: Mutex<HashMap<(Uuid, String), FiscalNoteRef>>,
    sales: Mutex<Vec<(Uuid, Uuid, SaleNote)>>,
}

impl FakeFiscalNoteDirectory {
    pub fn insert(&self, company_id: Uuid, access_key: &str, note: FiscalNoteRef) {
        self.notes
            .lock()
            .unwrap()
            .insert((company_id, access_key.to_string()), note);
    }

    /// An authorized note; the first one is number 1203, the next one 1204.
    pub fn issue_for_sale(&self, company_id: Uuid, sale_id: Uuid) -> SaleNote {
        self.add(company_id, sale_id, false)
    }

    /// A note the tax office hasn't answered yet.
    pub fn send_for_sale(&self, company_id: Uuid, sale_id: Uuid) -> SaleNote {
        self.add(company_id, sale_id, true)
    }

    fn add(&self, company_id: Uuid, sale_id: Uuid, processing: bool) -> SaleNote {
        let mut sales = self.sales.lock().unwrap();
        let note = SaleNote {
            invoice_id: Uuid::now_v7(),
            number: (1_203 + sales.len()).to_string(),
            processing,
        };
        sales.push((company_id, sale_id, note.clone()));
        note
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

    async fn sale_notes(
        &self,
        company_id: Uuid,
        sale_ids: &[Uuid],
    ) -> Result<Vec<SaleNote>, UseCaseError> {
        Ok(self
            .sales
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, sale, _)| *company == company_id && sale_ids.contains(sale))
            .map(|(_, _, note)| note.clone())
            .collect())
    }
}
