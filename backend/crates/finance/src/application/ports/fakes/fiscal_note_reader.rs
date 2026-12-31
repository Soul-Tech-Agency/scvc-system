use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::NoteDirection;
use uuid::Uuid;

use crate::application::ports::fiscal_note_reader::{FiscalNoteReader, NoteForTitle};

/// Every note is an exit until `set_direction` says otherwise.
#[derive(Default)]
pub struct FakeFiscalNoteReader {
    notes: Mutex<HashMap<(Uuid, Uuid), NoteForTitle>>,
    directions: Mutex<HashMap<Uuid, Option<NoteDirection>>>,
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

    pub fn set_direction(&self, invoice_id: Uuid, direction: Option<NoteDirection>) {
        self.directions
            .lock()
            .unwrap()
            .insert(invoice_id, direction);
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

    async fn direction(
        &self,
        _company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteDirection>, UseCaseError> {
        Ok(self
            .directions
            .lock()
            .unwrap()
            .get(&invoice_id)
            .copied()
            .unwrap_or(Some(NoteDirection::Outbound)))
    }
}
