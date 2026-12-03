use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::{StockLinks, Ticket, TicketDraft};
use crate::enterprise::value_objects::{Direction, StockStatus};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TicketFilter {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) scale_code: Option<String>,
    pub(crate) direction: Option<Direction>,
    pub(crate) stock_status: Vec<StockStatus>,
    pub(crate) product_alias_id: Option<Uuid>,
    pub(crate) participant_alias_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) partner_type: Option<PartnerType>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Registered {
    Created(Ticket),
    Existing(Ticket),
}

pub(crate) type TicketFinish =
    Box<dyn FnOnce(&mut Ticket, &StockLinks) -> (ActionPerformed, Vec<EventEnvelope>) + Send>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AlertGroup {
    pub(crate) company_id: Uuid,
    pub(crate) scale_id: Uuid,
    pub(crate) scale_name: String,
    pub(crate) responsible_user_id: Uuid,
    pub(crate) ticket_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TicketTotals {
    pub(crate) direction: Direction,
    pub(crate) third_party: bool,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) count: i64,
    pub(crate) net_weight_kg: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct NeedsAttention {
    pub(crate) awaiting_links: i64,
    pub(crate) rejected: i64,
}

pub(crate) type AlertEffects = Box<dyn FnOnce(u64) -> (ActionPerformed, Vec<EventEnvelope>) + Send>;

#[async_trait]
pub(crate) trait TicketRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError>;
    async fn find_with_links(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Ticket, StockLinks)>, RepositoryError>;
    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Ticket, StockLinks)>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &TicketFilter,
        page: &PageRequest,
    ) -> Result<Page<Ticket>, RepositoryError>;
    async fn totals_between(
        &self,
        company_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<TicketTotals>, RepositoryError>;
    async fn needs_attention(&self, company_id: Uuid) -> Result<NeedsAttention, RepositoryError>;
    async fn register(
        &self,
        draft: &TicketDraft,
        finish: TicketFinish,
    ) -> Result<Outcome<Registered>, RepositoryError>;
    async fn save_stock(
        &self,
        ticket: &Ticket,
        expected: StockStatus,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError>;
    async fn skip(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
    async fn remove(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn purge(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn ready_for_stock(&self, limit: i64) -> Result<Vec<(Uuid, Uuid)>, RepositoryError>;
    async fn alert_groups(&self, now: DateTime<Utc>) -> Result<Vec<AlertGroup>, RepositoryError>;
    async fn alert(
        &self,
        group: &AlertGroup,
        now: DateTime<Utc>,
        effects: AlertEffects,
    ) -> Result<u64, RepositoryError>;
}
