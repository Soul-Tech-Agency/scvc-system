pub mod allocation;
pub mod charge_profile;
pub mod charges;
pub mod company;
pub mod cost_center;
pub mod costs;
pub mod defaults;
pub mod document;
pub mod employee_names;
pub mod figures;
#[cfg(test)]
mod figures_tests;
pub mod guide;
pub mod import;
pub mod net_pay;
pub mod provision_opening;
pub mod provisions;
pub mod reconciliation;
pub mod revenue_code;
pub mod rubric;
pub mod run;

#[cfg(test)]
pub(crate) mod fixtures;

use shared_kernel::{Actor, CallerKind, RepositoryError, UseCaseError};
use uuid::Uuid;

pub use shared_kernel::value_objects::{PAYROLL_READ, PAYROLL_SUMMARY_READ};

pub const PAYROLL_CREATE: &str = "payroll:create";
pub const PAYROLL_UPDATE: &str = "payroll:update";
/// The company's accountant records the month's guides, with no other access to the payroll
/// (FOL F13). Only an owner grants it.
pub const PAYROLL_GUIDE_MANAGE: &str = "payroll_guide:manage";
pub const EMPLOYEE_READ: &str = "employee:read";
pub const TITLE_READ: &str = "title:read";

pub const AUDIT_READ_PERMISSION: &str = PAYROLL_READ;

pub fn require_any(actor: &Actor, permissions: &[&'static str]) -> Result<(), UseCaseError> {
    if permissions.iter().any(|permission| actor.has(permission)) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden(
            permissions.first().copied().unwrap_or(PAYROLL_READ),
        ))
    }
}

pub fn require_write(actor: &Actor, permission: &'static str) -> Result<(), UseCaseError> {
    actor.require(permission)?;
    actor.require(PAYROLL_READ)
}

/// A guide write: `payroll_guide:manage`, or the payroll's own `permission`.
pub fn require_guide(actor: &Actor, permission: &'static str) -> Result<(), UseCaseError> {
    if actor.has(PAYROLL_GUIDE_MANAGE) {
        return Ok(());
    }
    require_write(actor, permission)
}

pub fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

pub fn actor_id(actor: &Actor) -> Uuid {
    match actor.caller().kind() {
        CallerKind::User(id) | CallerKind::Integration(id) => *id,
        CallerKind::System | CallerKind::Anonymous => Uuid::nil(),
    }
}

pub fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}

pub fn map_conflict(
    error: RepositoryError,
    constraint: &str,
    mapped: impl FnOnce() -> UseCaseError,
) -> UseCaseError {
    match error {
        RepositoryError::Conflict(found) if found == constraint => mapped(),
        other => other.into(),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}

pub fn single_chunk(bytes: Vec<u8>) -> shared_kernel::storage::ByteStream {
    use futures_util::StreamExt;
    futures_util::stream::once(async move { Ok(bytes::Bytes::from(bytes)) }).boxed()
}

pub async fn read_all(
    file: shared_kernel::storage::StoredFile,
    limit: u64,
) -> Result<Vec<u8>, UseCaseError> {
    use futures_util::StreamExt;
    let mut body = file.body;
    let mut bytes = Vec::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        if (bytes.len() + chunk.len()) as u64 > limit {
            return Err(UseCaseError::Repository(RepositoryError::Unexpected(
                "stored file larger than its limit".into(),
            )));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
