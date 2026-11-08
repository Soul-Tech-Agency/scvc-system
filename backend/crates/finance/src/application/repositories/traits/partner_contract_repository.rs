use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_number::ContractNumber;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartnerContractFilter {
    pub open: Option<bool>,
    pub seller_id: Option<Uuid>,
    pub buyer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerContractLoad {
    pub withdrawal_id: Uuid,
    pub partner_contract_id: Uuid,
    pub withdrawn_on: NaiveDate,
    pub ticket_id: Option<Uuid>,
    pub quantity: i64,
    pub harvest_id: Option<Uuid>,
    pub fee_status: CommercialStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenToDeliverQuery {
    pub seller_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub exclude_id: Option<Uuid>,
}

#[async_trait]
pub trait PartnerContractRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerContract>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerContractFilter,
        page: &PageRequest,
    ) -> Result<Page<PartnerContract>, RepositoryError>;

    /// Every contract not removed that passes the filter, with no paging (the harvest position
    /// and the linkable read are bounded by one harvest or one seller and product).
    async fn find_all(
        &self,
        company_id: Uuid,
        filter: &PartnerContractFilter,
    ) -> Result<Vec<PartnerContract>, RepositoryError>;

    /// The (seller, product) pairs, among those asked, that have at least one open contract.
    async fn open_pairs(
        &self,
        company_id: Uuid,
        pairs: &[(Uuid, Uuid)],
    ) -> Result<HashSet<(Uuid, Uuid)>, RepositoryError>;

    async fn delivered(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError>;

    async fn numbers(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError>;

    async fn loads(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<PartnerContractLoad>, RepositoryError>;

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError>;

    async fn number_taken(
        &self,
        company_id: Uuid,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn seller_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError>;

    async fn open_to_deliver(
        &self,
        company_id: Uuid,
        query: OpenToDeliverQuery,
    ) -> Result<i64, RepositoryError>;
}
