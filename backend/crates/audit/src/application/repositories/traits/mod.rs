pub(crate) mod change_record_repository;
pub(crate) mod partition_repository;
pub(crate) mod purged_subject_repository;
pub(crate) mod request_record_repository;

use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegisterOutcome {
    Inserted,
    Duplicate,
    Stale,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LateCheck<'a> {
    pub(crate) ids: &'a [Uuid],
    pub(crate) purged: usize,
}
