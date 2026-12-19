use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::board_price_directory::{BoardPriceDirectory, BoardPriceInEffect};

#[derive(Default)]
pub struct FakeBoardPriceDirectory {
    prices: Vec<(Uuid, Uuid, DateTime<Utc>, BoardPriceInEffect)>,
}

impl FakeBoardPriceDirectory {
    pub fn with(
        mut self,
        company_id: Uuid,
        product_id: Uuid,
        since: DateTime<Utc>,
        price_per_sack: i64,
    ) -> Self {
        self.prices.push((
            company_id,
            product_id,
            since,
            BoardPriceInEffect {
                board_price_id: Uuid::now_v7(),
                price_per_sack,
            },
        ));
        self
    }
}

#[async_trait]
impl BoardPriceDirectory for FakeBoardPriceDirectory {
    async fn in_effect(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        at: DateTime<Utc>,
    ) -> Result<HashMap<Uuid, BoardPriceInEffect>, UseCaseError> {
        let mut found: HashMap<Uuid, (DateTime<Utc>, BoardPriceInEffect)> = HashMap::new();
        for (company, product, since, price) in &self.prices {
            if *company != company_id || !product_ids.contains(product) || *since > at {
                continue;
            }
            if found.get(product).is_none_or(|(latest, _)| since > latest) {
                found.insert(*product, (*since, *price));
            }
        }
        Ok(found
            .into_iter()
            .map(|(product, (_, price))| (product, price))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[tokio::test]
    async fn the_price_in_effect_is_the_latest_of_the_company_up_to_the_moment() {
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        let now = Utc::now();
        let board = FakeBoardPriceDirectory::default()
            .with(company_id, product_id, now - Duration::days(2), 6_000)
            .with(company_id, product_id, now - Duration::days(1), 6_500)
            .with(company_id, product_id, now + Duration::days(1), 7_000)
            .with(Uuid::now_v7(), product_id, now, 9_000);

        let found = board
            .in_effect(company_id, &[product_id], now)
            .await
            .unwrap();
        assert_eq!(found[&product_id].price_per_sack, 6_500);
        let other = board
            .in_effect(Uuid::now_v7(), &[product_id], now)
            .await
            .unwrap();
        assert!(other.is_empty());
    }
}
