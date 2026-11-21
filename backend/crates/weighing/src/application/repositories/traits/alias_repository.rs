use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::CountAction;
use crate::enterprise::entities::{DiscountAlias, ParticipantAlias, ProductAlias};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ParticipantAliasFilter {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) partner_type: Option<PartnerType>,
    pub(crate) linked: Option<bool>,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) search: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProductAliasFilter {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) linked: Option<bool>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) search: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DiscountAliasFilter {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) search: Option<String>,
}

#[async_trait]
pub(crate) trait AliasRepository: Send + Sync {
    async fn find_participant(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError>;
    async fn list_participants(
        &self,
        company_id: Uuid,
        filter: &ParticipantAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ParticipantAlias>, RepositoryError>;
    async fn update_participant(
        &self,
        alias: &ParticipantAlias,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
    async fn unlink_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: CountAction,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError>;
    async fn find_product(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError>;
    async fn list_products(
        &self,
        company_id: Uuid,
        filter: &ProductAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ProductAlias>, RepositoryError>;
    async fn update_product(
        &self,
        alias: &ProductAlias,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
    async fn unlink_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        action: CountAction,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError>;
    async fn find_discount(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError>;
    async fn list_discounts(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError>;
}
