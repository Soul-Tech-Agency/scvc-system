use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::ticket_direction::TicketDirection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketInfo {
    pub id: Uuid,
    pub scale_code: String,
    pub direction: TicketDirection,
    pub net_weight_kg: i64,
    pub carrier_id: Option<Uuid>,
    pub second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedExit {
    pub id: Uuid,
    pub scale_code: String,
    pub product_id: Uuid,
    pub quantity_grams: i64,
    pub customer_id: Option<Uuid>,
    pub second_weighing_at: DateTime<Utc>,
    /// It may redo a ticket deleted at the scale and not reviewed yet: a closing leaves it out.
    pub old_one_in_review: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketStockStatus {
    Posted,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceTicketInfo {
    pub id: Uuid,
    pub scale_code: String,
    pub direction: TicketDirection,
    pub third_party: bool,
    pub net_weight_kg: i32,
    pub final_weight_grams: Option<i64>,
    pub owner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub stock_status: TicketStockStatus,
    /// The ticket's stock entry while posted (ADR 0034 D15.2, S3-W)
    pub stock_movement_id: Option<Uuid>,
    pub moisture_values: Vec<Decimal>,
    pub second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceTicketCursor {
    pub second_weighing_at: DateTime<Utc>,
    pub id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceTicketSearch {
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub from: NaiveDate,
    pub until: NaiveDate,
    pub after: Option<ServiceTicketCursor>,
    pub limit: u8,
}

pub const MAX_SERVICE_TICKET_PAGE: u8 = 200;

#[async_trait]
pub trait TicketDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError>;

    async fn refused_own_stock_exits(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        harvest_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<RefusedExit>, UseCaseError>;

    /// How many tickets typed by hand wait for approval: the ones that chose the harvest, and the
    /// ones without a harvest, of these products, weighed in the period.
    async fn manual_tickets_awaiting_approval(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        harvest_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<i64, UseCaseError>;

    async fn service_tickets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ServiceTicketInfo>, UseCaseError>;

    async fn search_service_tickets(
        &self,
        company_id: Uuid,
        search: ServiceTicketSearch,
    ) -> Result<Vec<ServiceTicketInfo>, UseCaseError>;
}
