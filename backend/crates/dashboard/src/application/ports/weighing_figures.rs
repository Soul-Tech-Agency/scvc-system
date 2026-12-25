use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;
use crate::enterprise::value_objects::month_window::MonthWindow;

/// The grams weighed in a month, after the discounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeighedMonth {
    pub month: NaiveDate,
    pub inbound: i128,
    pub outbound: i128,
}

#[async_trait]
pub trait WeighingFigures: Send {
    async fn weighed_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<WeighedMonth>, UseCaseError>;
}
