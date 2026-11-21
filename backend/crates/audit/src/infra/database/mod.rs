pub(crate) mod change_record_repository;
pub(crate) mod partition_repository;
pub(crate) mod purged_subject_repository;
pub(crate) mod request_record_repository;

#[cfg(test)]
mod tests;

use std::fmt::Write;

use sha2::{Digest, Sha256};
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

pub(crate) use change_record_repository::PgChangeRecordRepository;
pub(crate) use partition_repository::PgPartitionRepository;
pub(crate) use purged_subject_repository::PgPurgedSubjectRepository;
pub(crate) use request_record_repository::PgRequestRecordRepository;

use crate::application::repositories::traits::LateCheck;

pub(crate) const INBOX: &str = "audit.inbox";

pub(crate) fn corrupt<E: std::error::Error + Send + Sync + 'static>(error: E) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

pub(crate) fn subject_hash(id: Uuid) -> String {
    Sha256::digest(id.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

pub(crate) async fn passes_late_check(
    conn: &mut PgConnection,
    check: LateCheck<'_>,
) -> Result<bool, RepositoryError> {
    if check.ids.is_empty() {
        return Ok(check.purged == 0);
    }
    sqlx::query(
        "SELECT pg_advisory_xact_lock_shared(hashtextextended('audit.subject:' || id::text, 0)) \
         FROM unnest($1::uuid[]) AS ids(id)",
    )
    .bind(check.ids)
    .execute(&mut *conn)
    .await?;
    let hashes: Vec<String> = check.ids.iter().copied().map(subject_hash).collect();
    let purged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit.purged_subjects WHERE subject_hash = ANY($1)",
    )
    .bind(&hashes)
    .fetch_one(&mut *conn)
    .await?;
    Ok(usize::try_from(purged).is_ok_and(|purged| purged == check.purged))
}
