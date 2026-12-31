use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// ADR 0032 D3.4: finance's harvest closings, read by inventory through the
/// composition root (inventory never reads finance's tables).
#[async_trait]
pub trait HarvestClosingDirectory: Send + Sync {
    /// The harvests among `harvest_ids` with a closing in force (not
    /// reopened; partial closings included).
    async fn in_force(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;

    /// Every harvest of the company with a closing in force, by the same rule.
    async fn all_in_force(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError>;

    /// The grams of the company's own stock the closing in force of each of `harvest_ids` keeps, per
    /// harvest and product. One not known is absent.
    async fn stock_kept(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
    ) -> Result<HashMap<(Uuid, Uuid), i64>, UseCaseError>;
}
