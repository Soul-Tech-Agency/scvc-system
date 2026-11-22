pub(crate) mod anonymize;
pub(crate) mod ungroup;

use std::ops::AddAssign;

use chrono::Utc;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::enterprise::entities::PurgedSubject;

pub(crate) const BATCH_SIZE: i64 = 500;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Rewritten {
    records: u64,
    stuck: bool,
}

impl AddAssign for Rewritten {
    fn add_assign(&mut self, other: Self) {
        self.records += other.records;
        self.stuck |= other.stuck;
    }
}

async fn anonymize_requests(
    repository: &dyn RequestRecordRepository,
    subject: &PurgedSubject,
) -> Result<Rewritten, UseCaseError> {
    let mut rewritten = Rewritten::default();
    loop {
        let mut batch = repository
            .anonymizable(subject.subject_id(), BATCH_SIZE)
            .await?;
        if batch.is_empty() {
            return Ok(rewritten);
        }
        let now = Utc::now();
        for record in &mut batch {
            record.anonymize(subject, Uuid::new_v4(), now);
        }
        let saved = repository.save_anonymized(subject, &batch).await?;
        if saved == 0 {
            return Ok(stuck(rewritten, "request_records"));
        }
        rewritten.records += saved;
    }
}

async fn clear_sign_in_requests(
    repository: &dyn RequestRecordRepository,
    user_id: Uuid,
) -> Result<Rewritten, UseCaseError> {
    let mut rewritten = Rewritten::default();
    loop {
        let mut batch = repository.sign_in_requests(user_id, BATCH_SIZE).await?;
        if batch.is_empty() {
            return Ok(rewritten);
        }
        let now = Utc::now();
        batch.retain_mut(|record| record.clear_client(now));
        let saved = repository.save_cleared(&batch).await?;
        if saved == 0 {
            return Ok(stuck(rewritten, "sign_in_requests"));
        }
        rewritten.records += saved;
    }
}

async fn anonymize_changes(
    repository: &dyn ChangeRecordRepository,
    subject: &PurgedSubject,
) -> Result<Rewritten, UseCaseError> {
    let mut rewritten = Rewritten::default();
    loop {
        let batch = repository
            .anonymize_batch(subject, BATCH_SIZE, Utc::now())
            .await?;
        if batch.found == 0 {
            return Ok(rewritten);
        }
        if batch.saved == 0 {
            return Ok(stuck(rewritten, "change_records"));
        }
        rewritten.records += batch.saved;
    }
}

fn stuck(rewritten: Rewritten, records: &'static str) -> Rewritten {
    tracing::warn!(
        records,
        rewritten = rewritten.records,
        "an anonymization batch rewrote nothing; the subject is skipped"
    );
    Rewritten {
        stuck: true,
        ..rewritten
    }
}
