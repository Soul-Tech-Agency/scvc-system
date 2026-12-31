use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::company_withdrawal::CompanyWithdrawal;
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompanyWithdrawalFilter {
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<CompanyWithdrawalStatus>,
    pub period: DatePeriod,
    pub ticket_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
}

/// What left of one product and harvest, over the whole filter. Without a status in the filter, the
/// ended withdrawals stay out of `quantity` and `cost`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompanyWithdrawalGroup {
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    /// The average the company paid for it, as in the harvest position; `None` with no purchase
    /// priced.
    pub average_price: Option<i64>,
    pub quantity: i64,
    /// The sum of each withdrawal at that average; `None` without one.
    pub cost: Option<i64>,
}

#[async_trait]
pub trait CompanyWithdrawalRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyWithdrawal>, RepositoryError>;

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<CompanyWithdrawal>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CompanyWithdrawalFilter,
        page: &PageRequest,
    ) -> Result<Page<CompanyWithdrawal>, RepositoryError>;

    async fn groups(
        &self,
        company_id: Uuid,
        filter: &CompanyWithdrawalFilter,
    ) -> Result<Vec<CompanyWithdrawalGroup>, RepositoryError>;
}
