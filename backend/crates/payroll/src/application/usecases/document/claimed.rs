use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use shared_kernel::storage::{StagedClaim, StagedUploads};

/// An upload held by this request. Dropped without `settle` or `release` (the request was
/// interrupted), it is released in the background once nothing else holds it.
pub(crate) struct Claimed {
    uploads: Arc<dyn StagedUploads>,
    claim: StagedClaim,
    done: AtomicBool,
}

impl Claimed {
    pub(crate) fn new(uploads: Arc<dyn StagedUploads>, claim: StagedClaim) -> Arc<Self> {
        Arc::new(Self {
            uploads,
            claim,
            done: AtomicBool::new(false),
        })
    }

    pub(crate) async fn settle(&self) {
        if let Err(error) = self.uploads.settle(&self.claim).await {
            tracing::warn!(%error, "payroll document attached but its upload was not settled");
        }
        self.done.store(true, Ordering::SeqCst);
    }

    pub(crate) async fn release(&self) {
        release(&*self.uploads, &self.claim).await;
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
            runtime.spawn(async move { release(&*uploads, &claim).await });
        }
    }
}

async fn release(uploads: &dyn StagedUploads, claim: &StagedClaim) {
    if let Err(error) = uploads.release(claim).await {
        tracing::warn!(%error, "payroll upload not released after an attach that did not finish");
    }
}
