use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use shared_kernel::storage::{StagedClaim, StagedUploads};
use uuid::Uuid;

/// An upload held by this request. Dropped without `settle` or `release` (the request was
/// interrupted), it is released in the background once nothing else holds it.
pub(crate) struct Claimed {
    uploads: Arc<dyn StagedUploads>,
    claim: StagedClaim,
    document_id: OnceLock<Uuid>,
    done: AtomicBool,
}

impl Claimed {
    pub(crate) fn new(uploads: Arc<dyn StagedUploads>, claim: StagedClaim) -> Arc<Self> {
        Arc::new(Self {
            uploads,
            claim,
            document_id: OnceLock::new(),
            done: AtomicBool::new(false),
        })
    }

    /// The document being attached, for the warnings.
    pub(crate) fn attaching(&self, document_id: Uuid) {
        self.document_id.get_or_init(|| document_id);
    }

    pub(crate) async fn settle(&self, document_id: Uuid) {
        if let Err(error) = self.uploads.settle(&self.claim).await {
            tracing::warn!(%document_id, %error, "payroll document attached but its upload was not settled");
        }
        self.done.store(true, Ordering::SeqCst);
    }

    pub(crate) async fn release(&self) {
        release(&*self.uploads, &self.claim, self.document_id.get().copied()).await;
        self.done.store(true, Ordering::SeqCst);
    }
}

impl Drop for Claimed {
    fn drop(&mut self) {
        if *self.done.get_mut() {
            return;
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let (uploads, claim) = (self.uploads.clone(), self.claim);
            let document_id = self.document_id.get().copied();
            runtime.spawn(async move { release(&*uploads, &claim, document_id).await });
        }
    }
}

async fn release(uploads: &dyn StagedUploads, claim: &StagedClaim, document_id: Option<Uuid>) {
    if let Err(error) = uploads.release(claim).await {
        tracing::warn!(document_id = document_id.map(tracing::field::display), %error, "payroll upload not released after an attach that did not finish");
    }
}
