use std::collections::BTreeSet;

use chrono::NaiveDate;
use shared_kernel::value_objects::{CompanyKind, Email, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipSummary {
    pub member_id: Uuid,
    pub owner: bool,
    pub permissions: BTreeSet<String>,
    pub company_kind: CompanyKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberName {
    pub user_id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberPerson {
    pub user_id: Uuid,
    pub name: String,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberContact {
    pub user_id: Uuid,
    pub name: String,
    pub email: Option<Email>,
    pub email_proven: bool,
    pub phone: Phone,
    pub phone_proven: bool,
    pub owner: bool,
    /// The Brasília day the current membership began: the one a termination is compared with.
    pub joined_on: NaiveDate,
}
