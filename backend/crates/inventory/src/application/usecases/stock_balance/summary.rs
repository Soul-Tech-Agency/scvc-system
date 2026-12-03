use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::{GrainStock, StockBalanceRepository};

pub(crate) struct SummarizeStockRequest;

pub(crate) struct StockSummary {
    pub(crate) date: NaiveDate,
    pub(crate) as_of: DateTime<Utc>,
    pub(crate) products: Vec<GrainStock>,
}

pub(crate) struct SummarizeStockResponse {
    pub(crate) data: StockSummary,
}

pub(crate) struct SummarizeStockUseCase {
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
}

impl SummarizeStockUseCase {
    pub(crate) fn new(stock_balance_repository: Arc<dyn StockBalanceRepository>) -> Self {
        Self {
            stock_balance_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: SummarizeStockRequest,
    ) -> Result<SummarizeStockResponse, UseCaseError> {
        actor.require("stock_balance:read")?;

        let as_of = Utc::now();
        let products = self
            .stock_balance_repository
            .summarize_grain(actor.company_id())
            .await?;

        Ok(SummarizeStockResponse {
            data: StockSummary {
                date: as_of.with_timezone(&Sao_Paulo).date_naive(),
                as_of,
                products,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::Product;
    use crate::enterprise::entities::harvest::tests::soybean_2025;
    use crate::enterprise::entities::product::tests::{diesel, soybean};
    use crate::enterprise::entities::stock_balance::BalanceAddress;
    use crate::enterprise::value_objects::{Crop, MeasurementUnit, ProductCategory};

    fn corn(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Milho",
            ProductCategory::Grain(Crop::Corn),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    fn at(company_id: Uuid, product_id: Uuid, owner_id: Option<Uuid>) -> BalanceAddress {
        BalanceAddress {
            company_id,
            product_id,
            owner_id,
            harvest_id: None,
        }
    }

    async fn summarize(fake: Arc<FakeInventory>, actor: &Actor) -> Vec<GrainStock> {
        SummarizeStockUseCase::new(fake)
            .handle(actor, SummarizeStockRequest)
            .await
            .unwrap()
            .data
            .products
    }

    #[tokio::test]
    async fn sums_own_partners_and_partners_owing_per_grain_product() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        fake.add_product(soybean.clone());
        let harvest = soybean_2025(company_id);
        fake.add_harvest(harvest.clone());
        fake.set_balance(at(company_id, soybean.id(), None), 100_000, 0);
        fake.set_balance(
            BalanceAddress {
                harvest_id: Some(harvest.id()),
                ..at(company_id, soybean.id(), None)
            },
            14_000,
            0,
        );
        fake.set_balance(
            at(company_id, soybean.id(), Some(Uuid::now_v7())),
            45_000,
            0,
        );
        fake.set_balance(
            at(company_id, soybean.id(), Some(Uuid::now_v7())),
            -12_000,
            0,
        );

        let products = summarize(fake, &owner(company_id)).await;

        assert_eq!(
            products,
            [GrainStock {
                product_id: soybean.id(),
                product_name: "Soja".into(),
                total: 147_000,
                own: 114_000,
                partners: 33_000,
                partners_owing: -12_000,
            }]
        );
    }

    #[tokio::test]
    async fn returns_grain_products_without_stock_as_zeros_ordered_by_name() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let corn = corn(company_id);
        fake.add_product(soybean.clone());
        fake.add_product(corn.clone());
        fake.set_balance(at(company_id, soybean.id(), None), 0, 0);

        let products = summarize(fake, &owner(company_id)).await;

        assert_eq!(
            products.iter().map(|p| p.product_id).collect::<Vec<_>>(),
            [corn.id(), soybean.id()]
        );
        assert!(
            products
                .iter()
                .all(|p| p.total == 0 && p.own == 0 && p.partners == 0 && p.partners_owing == 0)
        );
    }

    #[tokio::test]
    async fn leaves_out_removed_and_non_grain_products() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let mut removed = soybean(company_id);
        removed.remove(Utc::now());
        let diesel = diesel(company_id);
        fake.add_product(removed.clone());
        fake.add_product(diesel.clone());
        fake.set_balance(at(company_id, diesel.id(), None), 3_000, 100);

        let products = summarize(fake, &owner(company_id)).await;

        assert!(products.is_empty());
    }

    #[tokio::test]
    async fn sees_only_the_active_company() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mine_product = soybean(company_id);
        fake.add_product(mine_product.clone());
        fake.set_balance(at(company_id, mine_product.id(), None), 1_000, 0);
        fake.add_product(soybean(other));

        let mine = summarize(fake.clone(), &owner(company_id)).await;
        let theirs = summarize(fake, &owner(other)).await;

        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].total, 1_000);
        assert_eq!(theirs.len(), 1);
        assert_eq!(theirs[0].total, 0);
    }

    #[tokio::test]
    async fn answers_the_date_in_brasilia() {
        let response = SummarizeStockUseCase::new(FakeInventory::new())
            .handle(&owner(Uuid::now_v7()), SummarizeStockRequest)
            .await
            .unwrap();

        assert_eq!(
            response.data.date,
            response.data.as_of.with_timezone(&Sao_Paulo).date_naive()
        );
    }

    #[tokio::test]
    async fn requires_stock_balance_read() {
        let company_id = Uuid::now_v7();
        let usecase = SummarizeStockUseCase::new(FakeInventory::new());

        let denied = usecase
            .handle(
                &restricted(company_id, &["movement:read"]),
                SummarizeStockRequest,
            )
            .await;
        let allowed = usecase
            .handle(
                &restricted(company_id, &["stock_balance:read"]),
                SummarizeStockRequest,
            )
            .await;

        assert!(is_forbidden(&denied));
        assert!(allowed.is_ok());
    }
}
