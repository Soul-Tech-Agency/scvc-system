pub(crate) mod anonymize;
pub(crate) mod ungroup;

use chrono::Utc;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::enterprise::entities::PurgedSubject;

pub(crate) const BATCH_SIZE: i64 = 500;

async fn anonymize_requests(
    repository: &dyn RequestRecordRepository,
    subject: &PurgedSubject,
) -> Result<u64, UseCaseError> {
    let mut saved_total = 0;
    loop {
        let mut batch = repository
            .anonymizable(subject.subject_id(), BATCH_SIZE)
            .await?;
        if batch.is_empty() {
            return Ok(saved_total);
        }
        let now = Utc::now();
        for record in &mut batch {
            record.anonymize(subject, Uuid::now_v7(), now);
        }
        let saved = repository.save_anonymized(subject, &batch).await?;
        if saved == 0 {
            return Err(no_progress());
        }
        saved_total += saved;
    }
}

async fn clear_sign_in_requests(
    repository: &dyn RequestRecordRepository,
    user_id: Uuid,
) -> Result<u64, UseCaseError> {
    let mut saved_total = 0;
    loop {
        let mut batch = repository.sign_in_requests(user_id, BATCH_SIZE).await?;
        if batch.is_empty() {
            return Ok(saved_total);
        }
        let now = Utc::now();
        batch.retain_mut(|record| record.clear_client(now));
        let saved = repository.save_cleared(&batch).await?;
        if saved == 0 {
            return Err(no_progress());
        }
        saved_total += saved;
    }
}

async fn anonymize_changes(
    repository: &dyn ChangeRecordRepository,
    subject: &PurgedSubject,
) -> Result<u64, UseCaseError> {
    let mut saved_total = 0;
    loop {
        let saved = repository
            .anonymize_batch(subject, BATCH_SIZE, Utc::now())
            .await?;
        if saved == 0 {
            return Ok(saved_total);
        }
        saved_total += saved;
    }
}

fn no_progress() -> UseCaseError {
    RepositoryError::Unexpected("anonymization made no progress".into()).into()
}
