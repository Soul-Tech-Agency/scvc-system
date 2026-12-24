use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use uuid::Uuid;

use super::claimed::Claimed;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::enterprise::entities::document::Document;

/// A file stored before its record. Until `saved`, dropping it (the request was interrupted) looks
/// for the record under the run's lock and deletes the file only when there is none.
pub(crate) struct Unsaved {
    file: StoredReport,
    done: bool,
}

#[derive(Clone)]
struct StoredReport {
    document_repository: Arc<dyn DocumentRepository>,
    storage: Arc<dyn FileStorage>,
    company_id: Uuid,
    run_id: Uuid,
    document_id: Uuid,
    key: String,
    /// Held until the file is decided, so an interrupted request frees its upload only then.
    _claimed: Option<Arc<Claimed>>,
}

impl Unsaved {
    pub(crate) fn new(
        document_repository: Arc<dyn DocumentRepository>,
        storage: Arc<dyn FileStorage>,
        run_id: Uuid,
        document: &Document,
        claimed: Option<Arc<Claimed>>,
    ) -> Self {
        Self {
            file: StoredReport {
                document_repository,
                storage,
                company_id: document.company_id(),
                run_id,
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

    /// After an attach that answered an error: whether the record is there anyway.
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

impl StoredReport {
    async fn keep_if_saved(&self) -> bool {
        match self
            .document_repository
            .is_saved(self.company_id, self.run_id, self.document_id)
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
