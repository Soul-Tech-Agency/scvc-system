use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{EventEnvelope, InboxEntry};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{MovementAction, MovementEvents, Outcome, WriteExtra};
use crate::enterprise::entities::Movement;
use crate::enterprise::value_objects::MovementOrigin;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MovementFilter {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) kind: Option<MovementKind>,
    pub(crate) used_in_harvest_id: Option<Uuid>,
    pub(crate) origin: Option<String>,
    pub(crate) origin_id: Option<Uuid>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) own_stock: bool,
}

#[async_trait]
pub(crate) trait MovementRepository: Send + Sync {
    async fn find_visible(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError>;
    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: MovementOrigin,
    ) -> Result<Vec<Movement>, RepositoryError>;
    async fn is_reversed(&self, movement_id: Uuid) -> Result<bool, RepositoryError>;
    async fn find_reversal(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError>;
    async fn register(
        &self,
        movements: Vec<Movement>,
        action: MovementAction,
        events: MovementEvents,
        extra: WriteExtra,
    ) -> Result<Outcome<Vec<Movement>>, RepositoryError>;
    async fn answer(
        &self,
        events: &[EventEnvelope],
        inbox: &InboxEntry,
    ) -> Result<Outcome<()>, RepositoryError>;
}
