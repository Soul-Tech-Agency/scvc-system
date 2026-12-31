use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::enterprise::value_objects::print_sources::{
    CompanyPrint, ContractKind, ContractPrint, PartnerPrint,
};

#[async_trait]
pub trait CompanyPrintSource: Send + Sync {
    async fn find(&self, company_id: Uuid) -> Result<Option<CompanyPrint>, UseCaseError>;
}

#[async_trait]
pub trait PartnerPrintSource: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<PartnerPrint>, UseCaseError>;
}

#[async_trait]
pub trait ContractPrintSource: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<ContractPrint>, UseCaseError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractPick {
    pub id: Uuid,
    pub number: Option<String>,
    pub partner_id: Option<Uuid>,
    pub partner_name: Option<String>,
    pub product_name: Option<String>,
    pub harvest_name: Option<String>,
    pub quantity_grams: Option<i64>,
    /// In cents; only in a contract by value.
    pub agreed_value: Option<i64>,
    pub closed: bool,
    pub created_at: DateTime<Utc>,
}

#[async_trait]
pub trait ContractPicker: Send + Sync {
    async fn search(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<ContractPick>, UseCaseError>;
}
