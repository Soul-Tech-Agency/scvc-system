use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::scope::{HarvestScope, OwnerScope};
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::{MovementOrigin, OriginKind};
use crate::enterprise::value_objects::period::Period;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MovementFilter {
    pub product_id: Option<Uuid>,
    pub owner: OwnerScope,
    pub harvest: HarvestScope,
    pub kind: Option<MovementKind>,
    pub used_in_harvest_id: Option<Uuid>,
    pub origin: Option<OriginKind>,
    pub origin_id: Option<Uuid>,
    pub period: Period,
}

pub struct MovementRecords {
    pub actions: Vec<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
}

pub type RecordMovements<'a> = &'a (dyn Fn(&[Movement]) -> MovementRecords + Send + Sync);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Registration {
    Registered(Vec<Movement>),
    InsufficientStock,
    Overflow(usize),
    Unavailable(&'static str),
    AlreadyProcessed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsedItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

#[async_trait]
pub trait MovementRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError>;

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: MovementOrigin,
    ) -> Result<Vec<Movement>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError>;

    async fn used_in(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<UsedItem>, RepositoryError>;

    async fn register(
        &self,
        movements: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError>;

    async fn answer(
        &self,
        inbox: &InboxEntry,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;
}
