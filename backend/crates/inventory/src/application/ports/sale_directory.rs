use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// A contract a sale delivers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleContract {
    pub number: Option<String>,
    pub harvest_id: Uuid,
}

/// What the company sold of a product in a harvest, in grams, and its gross result, in cents, now and
/// with some loads moved. A result is `None` without a priced purchase and a priced sale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MovedSales {
    pub sold_before: i64,
    pub sold_after: i64,
    pub gross_result_before: Option<i64>,
    pub gross_result_after: Option<i64>,
}

#[async_trait]
pub trait SaleDirectory: Send + Sync {
    async fn titles_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError>;

    /// The contracts of the sale in force each movement created; one without any is absent.
    async fn contracts_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SaleContract>>, UseCaseError>;

    /// Per harvest and product, those of `harvest_ids` as if the sale of each movement in `moved`
    /// were of the harvest beside it, `None` for sem safra. One not known is absent.
    async fn sales_moved(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
        moved: &[(Uuid, Option<Uuid>)],
    ) -> Result<HashMap<(Uuid, Uuid), MovedSales>, UseCaseError>;
}
