use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// The cards saved on the dashboards of the company's current members (ADR 0053 D12).
#[async_trait]
pub trait SavedDashboardCards: Send + Sync {
    /// How many name each account. An account no card names is absent.
    async fn naming(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError>;
}
