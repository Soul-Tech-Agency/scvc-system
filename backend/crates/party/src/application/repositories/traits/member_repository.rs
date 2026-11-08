use async_trait::async_trait;
use shared_kernel::value_objects::{Email, Phone};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::member::Member;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberDetails {
    pub member: Member,
    pub name: String,
    pub email: Option<Email>,
    pub phone: Phone,
}

/// Only what a picker of another module's screen needs: no member id, role, permission or contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberName {
    pub user_id: Uuid,
    pub name: String,
}

#[async_trait]
pub trait MemberRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberDetails>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<MemberDetails>, RepositoryError>;

    /// Every active member of the company whose user isn't removed, ordered by name, then user id.
    async fn names(&self, company_id: Uuid) -> Result<Vec<MemberName>, RepositoryError>;
}
