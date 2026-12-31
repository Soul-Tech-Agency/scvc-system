use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::TicketStockKind;
use uuid::Uuid;

use crate::application::ports::closed_harvests::HarvestRef;

/// The load of a ticket that is out of the stock, as it would be sent now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketLoad {
    pub ticket_id: Uuid,
    pub kind: TicketStockKind,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub counterparty_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub without_harvest: bool,
    pub occurred_at: DateTime<Utc>,
}

/// What the stock has today where `inventory` would post a load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadBalance {
    pub quantity_grams: i64,
    /// Whether the load may take more than that.
    pub may_go_negative: bool,
    /// Whether the company takes this load out only by a field application.
    pub application_required: bool,
    /// Where it is, in the order an exit takes it: sem safra (`None`), then the oldest harvest.
    /// Empty when the product isn't grain.
    pub harvests: Vec<Option<HarvestRef>>,
}

/// What a movement took from the stock or put in it, and whose it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovedStock {
    pub product_id: Uuid,
    /// `None`: the company's own.
    pub owner_id: Option<Uuid>,
}

#[async_trait]
pub trait HarvestCatalog: Send + Sync {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError>;

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;

    /// The harvest `inventory` picks for a movement of the product at `at`
    /// (`Some(None)`: sem safra), or `None` when it cannot be told. Until
    /// `app` answers it, every answer is `None`.
    async fn harvest_at(
        &self,
        _company_id: Uuid,
        _product_id: Uuid,
        _at: DateTime<Utc>,
    ) -> Result<Option<Option<Uuid>>, UseCaseError> {
        Ok(None)
    }

    /// What the stock has today where `inventory` would post each load, in one read for all of
    /// them, by ticket. A load whose product is gone or is not measured in kilograms, or whose
    /// chosen harvest is gone or of another crop, has no answer.
    async fn balances(
        &self,
        company_id: Uuid,
        loads: &[TicketLoad],
    ) -> Result<HashMap<Uuid, LoadBalance>, UseCaseError>;

    /// What each of these movements moved, by movement; one of another company has no answer.
    async fn moved(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, MovedStock>, UseCaseError>;
}
