use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::saved_dashboard_cards::SavedDashboardCards;

/// Every account is named by 2 saved cards.
pub struct FakeSavedDashboardCards;

#[async_trait]
impl SavedDashboardCards for FakeSavedDashboardCards {
    async fn naming(
        &self,
        _: Uuid,
        account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        Ok(account_ids.iter().map(|id| (*id, 2)).collect())
    }
}
