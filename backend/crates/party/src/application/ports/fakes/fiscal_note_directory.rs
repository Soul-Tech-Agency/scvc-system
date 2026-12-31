use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;

/// The company and the document of each note still being sent.
#[derive(Default)]
pub struct FakeFiscalNoteDirectory(pub Vec<(Uuid, Document)>);

#[async_trait]
impl FiscalNoteDirectory for FakeFiscalNoteDirectory {
    async fn is_being_sent_to(
        &self,
        company_id: Uuid,
        document: &Document,
    ) -> Result<bool, UseCaseError> {
        Ok(self
            .0
            .iter()
            .any(|(company, sent)| *company == company_id && sent == document))
    }
}

pub fn no_notes() -> Arc<dyn FiscalNoteDirectory> {
    Arc::new(FakeFiscalNoteDirectory::default())
}
