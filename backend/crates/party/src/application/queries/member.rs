use std::collections::BTreeSet;

use shared_kernel::RepositoryError;
use shared_kernel::value_objects::{CompanyKind, Email, Phone};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    pub owner: bool,
    pub permissions: BTreeSet<String>,
    pub kind: CompanyKind,
}

pub async fn find_membership(
    _pool: &PgPool,
    _company_id: Uuid,
    _user_id: Uuid,
) -> Result<Option<Membership>, RepositoryError> {
    todo!()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberContact {
    pub user_id: Uuid,
    pub name: String,
    pub email: Email,
    pub phone: Phone,
    pub owner: bool,
}

pub async fn find_member_contacts(
    _pool: &PgPool,
    _company_id: Uuid,
) -> Result<Vec<MemberContact>, RepositoryError> {
    todo!()
}
