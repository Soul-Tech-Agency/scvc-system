use std::sync::Arc;

use shared_kernel::RepositoryError;
use shared_kernel::storage::FileStorage;
use uuid::Uuid;

use super::claimed::Claimed;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::enterprise::entities::document::Document;

/// A file stored before its record. Until `saved`, dropping it (the request was interrupted) looks
/// for the record under its lock and deletes the file only when there is none.
pub(crate) struct Unsaved {
    file: StoredFile,
    done: bool,
}

/// Where the record of a stored file is saved.
#[derive(Clone)]
pub(crate) enum Record {
    RunDocument {
        repository: Arc<dyn DocumentRepository>,
        run_id: Uuid,
    },
    Import(Arc<dyn ImportRepository>),
}

impl Record {
    async fn is_saved(&self, company_id: Uuid, document_id: Uuid) -> Result<bool, RepositoryError> {
        match self {
            Self::RunDocument { repository, run_id } => {
                repository.is_saved(company_id, *run_id, document_id).await
            }
            Self::Import(repository) => repository.is_saved(company_id, document_id).await,
        }
    }
}

#[derive(Clone)]
struct StoredFile {
    record: Record,
    storage: Arc<dyn FileStorage>,
    company_id: Uuid,
    document_id: Uuid,
    key: String,
    /// Held until the file is decided, so an interrupted request frees its upload only then.
    _claimed: Option<Arc<Claimed>>,
}

impl Unsaved {
    pub(crate) fn new(
        record: Record,
        storage: Arc<dyn FileStorage>,
        document: &Document,
        claimed: Option<Arc<Claimed>>,
    ) -> Self {
        Self {
            file: StoredFile {
                record,
                storage,
                company_id: document.company_id(),
                document_id: document.id(),
                key: document.storage_key(),
                _claimed: claimed,
            },
            done: false,
        }
    }

    pub(crate) fn saved(mut self) {
        self.done = true;
    }

    /// For a file that surely has no record.
    pub(crate) async fn discard(mut self) {
        self.file.delete().await;
        self.done = true;
    }

    /// After a save that answered an error: whether the record is there anyway.
    pub(crate) async fn confirm(mut self) -> bool {
        let saved = self.file.keep_if_saved().await;
        self.done = true;
        saved
    }
}

impl Drop for Unsaved {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let file = self.file.clone();
            runtime.spawn(async move { file.keep_if_saved().await });
        }
    }
}

impl StoredFile {
    async fn keep_if_saved(&self) -> bool {
        match self
            .record
            .is_saved(self.company_id, self.document_id)
            .await
        {
            Ok(true) => true,
            Ok(false) => {
                self.delete().await;
                false
            }
            Err(error) => {
                tracing::warn!(
                    document_id = %self.document_id,
                    %error,
                    "could not tell whether a payroll document was saved; its file is kept"
                );
                false
            }
        }
    }

    async fn delete(&self) {
        if let Err(error) = self.storage.delete(&self.key).await {
            tracing::warn!(
                document_id = %self.document_id,
                %error,
                "could not delete the file of a payroll document that was not saved"
            );
        }
    }
}
