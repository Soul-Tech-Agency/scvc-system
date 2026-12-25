use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::idempotency::{Attempt, Stored};

use super::FakeFinance;
use crate::application::repositories::traits::write_idempotency_repository::WriteIdempotencyRepository;

pub(super) fn stored(saved: &[(Attempt, uuid::Uuid)], attempt: &Attempt) -> Option<Stored> {
    let owner = |attempt: &Attempt| {
        (
            attempt.company_id,
            attempt.caller_kind,
            attempt.caller_id,
            attempt.key,
        )
    };
    saved
        .iter()
        .find(|(saved, _)| owner(saved) == owner(attempt))
        .map(|(saved, record_id)| Stored {
            request_hash: saved.request_hash.clone(),
            record_id: *record_id,
        })
}

#[async_trait]
impl WriteIdempotencyRepository for FakeFinance {
    async fn find(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(stored(&self.state().write_idempotency, attempt))
    }

    async fn sweep(&self) -> Result<u64, RepositoryError> {
        Ok(0)
    }
}
