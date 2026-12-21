use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WithdrawalFilter {
    pub producer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<CommercialStatus>,
    pub period: DatePeriod,
    pub ticket_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
    pub partner_contract_id: Option<Uuid>,
    pub fee_exemption: Option<FeeExemption>,
    pub shareholder_with_fee: bool,
}

#[async_trait]
pub trait WithdrawalRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<Withdrawal>, RepositoryError>;

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &WithdrawalFilter,
        page: &PageRequest,
    ) -> Result<Page<Withdrawal>, RepositoryError>;

    async fn pending(&self, company_id: Uuid) -> Result<Vec<Withdrawal>, RepositoryError>;
}
