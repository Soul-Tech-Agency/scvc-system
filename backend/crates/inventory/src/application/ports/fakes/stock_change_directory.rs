use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::stock_change_directory::{StockChange, StockChangeDirectory};

#[derive(Default)]
pub struct FakeStockChangeDirectory {
    changes: Vec<(Uuid, StockChange)>,
}

impl FakeStockChangeDirectory {
    pub fn with(mut self, company_id: Uuid, change: StockChange) -> Self {
        self.changes.push((company_id, change));
        self
    }
}

#[async_trait]
impl StockChangeDirectory for FakeStockChangeDirectory {
    async fn registered_since(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        except_user_id: Uuid,
        limit: i64,
    ) -> Result<Vec<StockChange>, UseCaseError> {
        let mut found: Vec<StockChange> = self
            .changes
            .iter()
            .filter(|(company, change)| {
                *company == company_id
                    && change.registered_at >= since
                    && change.registered_by != Some(except_user_id)
            })
            .map(|(_, change)| change.clone())
            .collect();
        found.sort_by_key(|change| std::cmp::Reverse(change.registered_at));
        found.truncate(usize::try_from(limit).unwrap());
        Ok(found)
    }
}
