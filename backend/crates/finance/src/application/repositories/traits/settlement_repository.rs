use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettlementFilter {
    pub title_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub period: DatePeriod,
}

#[async_trait]
pub trait SettlementRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<Settlement>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError>;

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError>;

    async fn of_offset(
        &self,
        company_id: Uuid,
        offset_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError>;

    /// ADR 0048 D3.4: whether any settlement of the title, live or reversed, belongs to an offset
    /// of a purpose other than `barter`.
    async fn has_offset_history(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// #140 A11.2: whether any of the titles has a live settlement of a live `not_charged` or
    /// `creditor_forgave` offset.
    async fn has_live_not_charged(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<bool, RepositoryError>;

    /// The sum of the title's live settlements of live `not_charged` or `creditor_forgave`
    /// offsets.
    async fn live_not_charged_amount(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<i64, RepositoryError>;

    async fn offset(&self, company_id: Uuid, id: Uuid) -> Result<Option<Offset>, RepositoryError>;

    async fn offsets(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<Offset>, RepositoryError>;

    async fn offsets_of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError>;

    async fn offsets_of_sale(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError>;
}
