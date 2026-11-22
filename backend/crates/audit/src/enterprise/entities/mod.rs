pub(crate) mod change_record;
pub(crate) mod purged_subject;
pub(crate) mod request_record;

pub(crate) use change_record::{ChangeRecord, ChangeRecordFields};
pub(crate) use purged_subject::PurgedSubject;
pub(crate) use request_record::{RequestRecord, RequestRecordFields};

pub(crate) const ANONYMIZED: &str = "[anonymized]";
pub(crate) const MASKED: &str = "[masked]";
