use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harvest {
    pub id: Uuid,
    pub name: String,
    pub crop: String,
    pub season: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}

#[async_trait]
pub trait HarvestCalendar: Send {
    async fn harvests(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<Vec<Harvest>, UseCaseError>;

    async fn harvests_in_progress(
        &mut self,
        call: SourceCall,
        crop: &str,
        on: NaiveDate,
    ) -> Result<Vec<Harvest>, UseCaseError>;
}
