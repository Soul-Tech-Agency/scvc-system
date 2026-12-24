//! An import repository whose next changes answer an error, saved or not.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::AccessKey;
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::import_repository::*;
use crate::enterprise::entities::invoice_import::{Decision, ImportBatch, ImportRow};
use crate::enterprise::value_objects::import::{Creator, ImportStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    Saved,
    NotSaved,
}

pub struct LostAnswers {
    repository: Arc<dyn ImportRepository>,
    answers: Mutex<VecDeque<Lost>>,
    check_fails: bool,
}

impl LostAnswers {
    pub fn new(repository: Arc<dyn ImportRepository>, answers: &[Lost], check_fails: bool) -> Self {
        Self {
            repository,
            answers: Mutex::new(answers.iter().copied().collect()),
            check_fails,
        }
    }
}

fn lost() -> RepositoryError {
    RepositoryError::Unexpected("the connection was lost".into())
}

#[async_trait]
impl ImportRepository for LostAnswers {
    async fn create(
        &self,
        batch: &ImportBatch,
        action: &ActionPerformed,
    ) -> Result<CreateOutcome, RepositoryError> {
        self.repository.create(batch, action).await
    }

    async fn find(
        &self,
        company_id: Uuid,
        created_by: &Creator,
        id: Uuid,
    ) -> Result<Option<ImportBatch>, RepositoryError> {
        self.repository.find(company_id, created_by, id).await
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ImportBatch>, RepositoryError> {
        self.repository.find_any(company_id, id).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        created_by: &Creator,
        status: Option<ImportStatus>,
        page: &PageRequest,
    ) -> Result<Page<ImportBatch>, RepositoryError> {
        self.repository
            .list(company_id, created_by, status, page)
            .await
    }

    async fn rows(
        &self,
        company_id: Uuid,
        import_id: Uuid,
    ) -> Result<Vec<ImportRow>, RepositoryError> {
        self.repository.rows(company_id, import_id).await
    }

    async fn change(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        apply: BatchChange,
    ) -> Result<BatchChanges, UseCaseError> {
        let answer = self.answers.lock().unwrap().pop_front();
        match answer {
            None => self.repository.change(company_id, import_id, apply).await,
            Some(answer) => {
                if answer == Lost::Saved {
                    self.repository.change(company_id, import_id, apply).await?;
                }
                Err(lost().into())
            }
        }
    }

    async fn unrecorded_objects(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, RepositoryError> {
        if self.check_fails {
            return Err(lost());
        }
        self.repository
            .unrecorded_objects(company_id, import_id, keys)
            .await
    }

    async fn notes_by_keys(
        &self,
        company_id: Uuid,
        keys: &[AccessKey],
    ) -> Result<Vec<KeyedNote>, RepositoryError> {
        self.repository.notes_by_keys(company_id, keys).await
    }

    async fn claim_confirm(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        decisions: &[(Uuid, Decision)],
        resume: bool,
    ) -> Result<ClaimOutcome, RepositoryError> {
        self.repository
            .claim_confirm(company_id, import_id, decisions, resume)
            .await
    }

    async fn commit_item(&self, item: ItemCommit<'_>) -> Result<ItemOutcome, UseCaseError> {
        self.repository.commit_item(item).await
    }

    async fn finish_confirm(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        confirmed_by: Creator,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.repository
            .finish_confirm(company_id, import_id, confirmed_by, action)
            .await
    }

    async fn expanding(&self, limit: i64) -> Result<Vec<ImportRow>, RepositoryError> {
        self.repository.expanding(limit).await
    }

    async fn expand_failed(&self, company_id: Uuid, file_id: Uuid) -> Result<i16, RepositoryError> {
        self.repository.expand_failed(company_id, file_id).await
    }

    async fn idempotency(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        caller: &Creator,
        key: Uuid,
    ) -> Result<Vec<IdempotencyEntry>, RepositoryError> {
        self.repository
            .idempotency(company_id, import_id, caller, key)
            .await
    }

    async fn key_batches(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError> {
        self.repository.key_batches(after, limit).await
    }

    async fn due_for_expiry(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError> {
        self.repository.due_for_expiry(now, limit).await
    }

    async fn stalled_confirms(
        &self,
        started_before: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError> {
        self.repository
            .stalled_confirms(started_before, limit)
            .await
    }

    async fn delete_old(&self, before: DateTime<Utc>, limit: i64) -> Result<u64, RepositoryError> {
        self.repository.delete_old(before, limit).await
    }

    async fn pending_deletions(&self, limit: i64) -> Result<Vec<PendingDeletion>, RepositoryError> {
        self.repository.pending_deletions(limit).await
    }

    async fn forget_deletion(&self, deletion: &PendingDeletion) -> Result<(), RepositoryError> {
        self.repository.forget_deletion(deletion).await
    }
}
