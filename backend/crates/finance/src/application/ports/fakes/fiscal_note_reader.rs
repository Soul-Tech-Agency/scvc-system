use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::fiscal_note_reader::{FiscalNoteReader, NoteForTitle};

#[derive(Default)]
pub struct FakeFiscalNoteReader {
    notes: Mutex<HashMap<(Uuid, Uuid), NoteForTitle>>,
}

impl FakeFiscalNoteReader {
    pub fn insert(&self, company_id: Uuid, note: NoteForTitle) {
        self.notes
            .lock()
            .unwrap()
            .insert((company_id, note.invoice_id), note);
    }

    pub fn change(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        apply: impl FnOnce(&mut NoteForTitle),
    ) {
        if let Some(note) = self
            .notes
            .lock()
            .unwrap()
            .get_mut(&(company_id, invoice_id))
        {
            apply(note);
        }
    }
}

#[async_trait]
impl FiscalNoteReader for FakeFiscalNoteReader {
    async fn note_for_title(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteForTitle>, UseCaseError> {
        Ok(self
            .notes
            .lock()
            .unwrap()
            .get(&(company_id, invoice_id))
            .cloned())
    }
}
