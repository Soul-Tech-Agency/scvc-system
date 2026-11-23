use std::sync::Arc;

use chrono::{DateTime, FixedOffset, NaiveDate, SubsecRound, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::{ProductStock, StockBalanceRepository};

pub(crate) struct SummarizeStockRequest {
    pub(crate) now: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StockSummary {
    pub(crate) date: NaiveDate,
    pub(crate) as_of: DateTime<FixedOffset>,
    pub(crate) products: Vec<ProductStock>,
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
        request: SummarizeStockRequest,
    ) -> Result<SummarizeStockResponse, UseCaseError> {
        actor.require("stock_balance:read")?;

        let products = self
            .stock_balance_repository
            .summary(actor.company_id())
            .await?;
        let local = request.now.with_timezone(&Sao_Paulo);

        Ok(SummarizeStockResponse {
            data: StockSummary {
                date: local.date_naive(),
                as_of: local.fixed_offset().trunc_subsecs(0),
                products,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::Product;
    use crate::enterprise::entities::harvest::tests::soybean_2025;
    use crate::enterprise::entities::product::tests::{diesel, soybean};
    use crate::enterprise::entities::stock_balance::BalanceAddress;
    use crate::enterprise::value_objects::{Crop, MeasurementUnit, ProductCategory};

    fn grain(company_id: Uuid, name: &str) -> Product {
        Product::new(
            company_id,
            name,
            ProductCategory::Grain(Crop::Corn),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    fn request() -> SummarizeStockRequest {
        SummarizeStockRequest {
            now: Utc.with_ymd_and_hms(2026, 11, 24, 2, 30, 0).unwrap()
                + chrono::Duration::milliseconds(750),
        }
    }

    #[tokio::test]
    async fn sums_each_grain_product_net_of_negative_balances() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let corn = grain(company_id, "Milho");
        let diesel = diesel(company_id);
        let mut removed = grain(company_id, "Milho velho");
        removed.remove(Utc::now());
        let harvest = soybean_2025(company_id);
        for product in [&soybean, &corn, &diesel, &removed] {
            fake.add_product(product.clone());
        }
        fake.add_harvest(harvest.clone());
        let at = |product_id, owner_id, harvest_id| BalanceAddress {
            company_id,
            product_id,
            owner_id,
            harvest_id,
        };
        let (producer, debtor, other_debtor) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        fake.set_balance(at(soybean.id(), None, None), 100_000, 0);
        fake.set_balance(at(soybean.id(), None, Some(harvest.id())), -10_000, 0);
        fake.set_balance(
            at(soybean.id(), Some(producer), Some(harvest.id())),
            45_000,
            0,
        );
        fake.set_balance(at(soybean.id(), Some(debtor), None), -12_000, 0);
        fake.set_balance(at(soybean.id(), Some(other_debtor), None), -3_000, 0);
        fake.set_balance(at(diesel.id(), None, None), 5_000, 100);
        fake.set_balance(at(removed.id(), None, None), 7_000, 0);
        fake.set_balance(
            BalanceAddress {
                company_id: Uuid::now_v7(),
                ..at(soybean.id(), None, None)
            },
            999,
            0,
        );

        let summary = SummarizeStockUseCase::new(fake.clone())
            .handle(&owner(company_id), request())
            .await
            .unwrap()
            .data;

        assert_eq!(summary.date, NaiveDate::from_ymd_opt(2026, 11, 23).unwrap());
        assert_eq!(summary.as_of.to_rfc3339(), "2026-11-23T23:30:00-03:00");
        let rows: Vec<_> = summary
            .products
            .iter()
            .map(|p| (p.product_id, p.total, p.own, p.partners, p.partners_owing))
            .collect();
        assert_eq!(
            rows,
            [
                (corn.id(), 0, 0, 0, 0),
                (soybean.id(), 120_000, 90_000, 30_000, -15_000),
            ]
        );
    }

    #[tokio::test]
    async fn reads_only_the_active_company_and_needs_stock_balance_read() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        fake.add_product(soybean(company_id));
        let usecase = SummarizeStockUseCase::new(fake.clone());

        let other = usecase
            .handle(&owner(Uuid::now_v7()), request())
            .await
            .unwrap();
        let denied = usecase
            .handle(&restricted(company_id, &["movement:read"]), request())
            .await;
        let member = usecase
            .handle(&restricted(company_id, &["stock_balance:read"]), request())
            .await
            .unwrap();

        assert!(other.data.products.is_empty());
        assert!(is_forbidden(&denied));
        assert_eq!(member.data.products.len(), 1);
    }
}
