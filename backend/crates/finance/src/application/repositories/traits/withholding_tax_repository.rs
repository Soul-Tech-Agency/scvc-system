use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::withholding_notice::WithholdingNotice;
use crate::enterprise::entities::withholding_tax::WithholdingTax;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WithholdingTaxFilter {
    pub active: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProducerTax {
    pub tax: WithholdingTax,
    pub setting: Option<bool>,
}

pub const MAX_NOTICES: usize = 100;

#[async_trait]
pub trait WithholdingTaxRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WithholdingTax>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<WithholdingTax>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &WithholdingTaxFilter,
        page: &PageRequest,
    ) -> Result<Page<WithholdingTax>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn of_producer(
        &self,
        company_id: Uuid,
        producer_id: Uuid,
    ) -> Result<Vec<ProducerTax>, RepositoryError>;

    /// The newest notices since a moment, newest first, at most `MAX_NOTICES`.
    async fn notices(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        only_moves: bool,
    ) -> Result<Vec<WithholdingNotice>, RepositoryError>;
}
