//! The daily "Expired documents" job's use case (Decision 4, Amendment 3 H2): purge what left
//! the UI when its retention ended (`outro` at once), delete the objects after each commit,
//! retry failed deletes, and sweep the documents' idempotency rows older than 24 h and the
//! registers' older than 7 days.
use chrono::{Duration, NaiveDate, Utc};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::link::{delete_purged_objects, purge_action};
use std::sync::Arc;

use shared_kernel::storage::FileStorage;

use super::{audited, delete_version_objects};
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::write_idempotency_repository::WriteIdempotencyRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::document::{Document, DocumentVersion};
use shared_kernel::retention::purgeable_through;

pub const BATCH: i64 = 500;

#[derive(Debug, Default)]
pub struct PurgeReport {
    pub purged: usize,
    pub skipped: usize,
    /// One for each document not purged and each purged version whose objects are still stored.
    pub failures: Vec<UseCaseError>,
    pub objects_retried: usize,
    pub idempotency_swept: u64,
    pub write_idempotency_swept: u64,
}

pub struct PurgeExpiredDocumentsUseCase {
    documents: Arc<dyn DocumentRepository>,
    write_idempotency: Arc<dyn WriteIdempotencyRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl PurgeExpiredDocumentsUseCase {
    pub fn new(
        documents: Arc<dyn DocumentRepository>,
        write_idempotency: Arc<dyn WriteIdempotencyRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            documents,
            write_idempotency,
            file_storage,
        }
    }

    /// `today` is computed in Brasília by the caller, never `CURRENT_DATE`.
    pub async fn handle(
        &self,
        actor: &Actor,
        today: NaiveDate,
    ) -> Result<PurgeReport, UseCaseError> {
        require_system(actor)?;
        let repository = &self.documents;
        let mut report = PurgeReport::default();
        let mut after: Option<Uuid> = None;
        // The retention ended for a document dated on or before this day (kernel retention).
        let cutoff = purgeable_through(today);
        loop {
            let batch = repository
                .purge_candidates(today, cutoff, after, BATCH)
                .await?;
            for (company_id, document_id) in &batch {
                let system = Actor::system(actor.caller().request_id(), *company_id);
                let action =
                    |document: &Document, versions: &[DocumentVersion], restricted: bool| {
                        audited(
                            purge_action(&system, document, versions, restricted),
                            &[],
                            &[],
                            restricted,
                        )
                    };
                match repository
                    .purge(*company_id, *document_id, today, cutoff, &action)
                    .await
                {
                    Ok(Some(versions)) => {
                        delete_purged_objects(&**repository, &*self.file_storage, &versions).await;
                        report.purged += 1;
                    }
                    Ok(None) => report.skipped += 1,
                    Err(error) => {
                        tracing::warn!(%document_id, error = %error, "could not purge an expired document; the next run tries again");
                        report.failures.push(error.into());
                    }
                }
            }
            after = batch.last().map(|(_, id)| *id);
            if (batch.len() as i64) < BATCH {
                break;
            }
        }
        report.objects_retried = self.retry_objects(&mut report.failures).await?;
        report.idempotency_swept = repository
            .sweep_idempotency(Utc::now() - Duration::hours(24))
            .await?;
        report.write_idempotency_swept = self.write_idempotency.sweep().await?;
        Ok(report)
    }

    /// The second pass: purged versions whose objects were not deleted (a missing object
    /// counts as deleted).
    async fn retry_objects(&self, failures: &mut Vec<UseCaseError>) -> Result<usize, UseCaseError> {
        let repository = &self.documents;
        let mut after = None;
        let mut retried = 0;
        loop {
            let pending = repository.objects_pending(after, BATCH).await?;
            let mut deleted = Vec::new();
            for version in &pending {
                if delete_version_objects(&*self.file_storage, version).await {
                    deleted.push(version.id);
                } else {
                    failures.push(
                        RepositoryError::Unexpected(
                            "a purged document's file is still stored".into(),
                        )
                        .into(),
                    );
                }
            }
            retried += deleted.len();
            if !deleted.is_empty() {
                repository.objects_deleted(&deleted).await?;
            }
            after = pending.last().map(|version| version.id);
            if (pending.len() as i64) < BATCH {
                break;
            }
        }
        Ok(retried)
    }
}
