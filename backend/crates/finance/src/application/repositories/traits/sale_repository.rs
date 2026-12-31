use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaleFilter {
    pub buyer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<CommercialStatus>,
    pub period: DatePeriod,
    pub contract_id: Option<Uuid>,
    pub ticket_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
    pub unallocated: Option<bool>,
    pub movement_kind: Option<MovementKind>,
    /// The loads a person must put in a contract (#159): from the company's stock, without a price
    /// and in no contract, of a buyer with an open sale contract of their product and harvest.
    pub awaiting_contract: Option<bool>,
}

#[async_trait]
pub trait SaleRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sale>, RepositoryError>;

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SaleFilter,
        page: &PageRequest,
    ) -> Result<Page<Sale>, RepositoryError>;

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError>;

    async fn awaiting_fixation(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError>;

    async fn awaiting_board_price(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Sale>, RepositoryError>;

    /// The unpriced sales of the contracts at the lousa, whatever their moment.
    async fn awaiting_contract_lousa(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError>;

    /// Those of every company that have a lousa in effect at their moment, oldest first, after
    /// the given one.
    async fn late_for_contract_lousa(
        &self,
        after: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> Result<Vec<Sale>, RepositoryError>;

    /// The sale of each allocation of the company, ended ones included.
    async fn sales_of_allocations(
        &self,
        company_id: Uuid,
        allocation_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, RepositoryError>;

    /// Whether a person has to place a load of this ticket to this buyer: an earlier one went to
    /// another buyer, or someone divided it, took it out of a contract, typed its price, or canceled
    /// the sale.
    async fn decided_on_ticket(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
        buyer_id: Uuid,
    ) -> Result<bool, RepositoryError>;
}
