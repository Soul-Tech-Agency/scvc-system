use async_trait::async_trait;
use shared_kernel::value_objects::{Email, Phone};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::queries::NamedMembership;
use crate::enterprise::entities::Member;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberDetails {
    pub(crate) member: Member,
    pub(crate) name: String,
    pub(crate) email: Email,
    pub(crate) phone: Option<Phone>,
}

#[async_trait]
pub(crate) trait MemberRepository: Send + Sync {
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
    async fn find_membership(
        &self,
        company_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<NamedMembership>, RepositoryError>;
}
