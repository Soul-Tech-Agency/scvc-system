use std::sync::Arc;

use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository, StockTotals};

#[derive(Default)]
pub(crate) struct TotalStockBalancesRequest {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) own_stock: bool,
    pub(crate) include_hidden: bool,
    pub(crate) negative: bool,
}

pub(crate) struct ProductStockTotals {
    pub(crate) product_id: Uuid,
    pub(crate) totals: StockTotals,
}

pub(crate) struct TotalStockBalancesResponse {
    pub(crate) data: ProductStockTotals,
}

pub(crate) struct TotalStockBalancesUseCase {
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
}

impl TotalStockBalancesUseCase {
    pub(crate) fn new(stock_balance_repository: Arc<dyn StockBalanceRepository>) -> Self {
        Self {
            stock_balance_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: TotalStockBalancesRequest,
    ) -> Result<TotalStockBalancesResponse, UseCaseError> {
        actor.require("stock_balance:read")?;

        let product_id = request
            .product_id
            .ok_or_else(|| DomainError::invalid("product_id", "Escolha um produto."))?;
        if request.own_stock && request.owner_id.is_some() {
            return Err(DomainError::invalid(
                "own_stock",
                "Escolha um parceiro ou o estoque próprio, não os dois.",
            )
            .into());
        }
        let filter = StockBalanceFilter {
            product_id: Some(product_id),
            owner_id: request.owner_id,
            harvest_id: request.harvest_id,
            category: None,
            subcategory: None,
            own_stock: request.own_stock,
            include_hidden: request.include_hidden,
            negative: request.negative,
        };
        let totals = self
            .stock_balance_repository
            .totals(actor.company_id(), &filter)
            .await?;

        Ok(TotalStockBalancesResponse {
            data: ProductStockTotals { product_id, totals },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{invalid_field, is_forbidden, owner, restricted};
    use crate::enterprise::entities::product::tests::{diesel, soybean};
    use crate::enterprise::entities::stock_balance::BalanceAddress;

    fn at(company_id: Uuid, product_id: Uuid, owner_id: Option<Uuid>) -> BalanceAddress {
        BalanceAddress {
            company_id,
            product_id,
            owner_id,
            harvest_id: None,
        }
    }

    fn of(product_id: Uuid) -> TotalStockBalancesRequest {
        TotalStockBalancesRequest {
            product_id: Some(product_id),
            ..TotalStockBalancesRequest::default()
        }
    }

    async fn totals(
        fake: Arc<FakeInventory>,
        actor: &Actor,
        request: TotalStockBalancesRequest,
    ) -> StockTotals {
        TotalStockBalancesUseCase::new(fake)
            .handle(actor, request)
            .await
            .unwrap()
            .data
            .totals
    }

    #[tokio::test]
    async fn sums_the_quantity_value_and_count_of_the_listed_balances() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let soybean = soybean(company_id);
        fake.add_product(diesel.clone());
        fake.add_product(soybean.clone());
        fake.set_balance(at(company_id, diesel.id(), None), 3_000, 1_800);
        fake.set_balance(
            at(company_id, diesel.id(), Some(Uuid::now_v7())),
            1_000,
            600,
        );
        fake.set_balance(at(company_id, diesel.id(), Some(Uuid::now_v7())), 0, 0);
        fake.set_balance(at(company_id, soybean.id(), None), 9_000, 0);
        fake.set_balance(at(Uuid::now_v7(), diesel.id(), None), 5_000, 100);

        let response = TotalStockBalancesUseCase::new(fake)
            .handle(&owner(company_id), of(diesel.id()))
            .await
            .unwrap();

        assert_eq!(response.data.product_id, diesel.id());
        assert_eq!(
            response.data.totals,
            StockTotals {
                quantity: 4_000,
                value: 2_400,
                count: 2,
            }
        );
    }

    #[tokio::test]
    async fn a_negative_grain_balance_lowers_the_quantity() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        fake.add_product(soybean.clone());
        fake.set_balance(at(company_id, soybean.id(), None), 10_000, 0);
        fake.set_balance(
            at(company_id, soybean.id(), Some(Uuid::now_v7())),
            -4_000,
            0,
        );

        let all = totals(fake.clone(), &owner(company_id), of(soybean.id())).await;
        let negative = totals(
            fake,
            &owner(company_id),
            TotalStockBalancesRequest {
                negative: true,
                ..of(soybean.id())
            },
        )
        .await;

        assert_eq!((all.quantity, all.count), (6_000, 2));
        assert_eq!((negative.quantity, negative.count), (-4_000, 1));
    }

    #[tokio::test]
    async fn applies_the_list_filters_and_include_hidden() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let producer = Uuid::now_v7();
        let soybean = soybean(company_id);
        fake.add_product(soybean.clone());
        fake.set_balance(at(company_id, soybean.id(), None), 1_000, 0);
        fake.set_balance(at(company_id, soybean.id(), Some(producer)), 2_000, 0);
        fake.set_balance(at(company_id, soybean.id(), Some(Uuid::now_v7())), 0, 0);

        let own = totals(
            fake.clone(),
            &owner(company_id),
            TotalStockBalancesRequest {
                own_stock: true,
                ..of(soybean.id())
            },
        )
        .await;
        let producer_only = totals(
            fake.clone(),
            &owner(company_id),
            TotalStockBalancesRequest {
                owner_id: Some(producer),
                ..of(soybean.id())
            },
        )
        .await;
        let hidden = totals(
            fake,
            &owner(company_id),
            TotalStockBalancesRequest {
                include_hidden: true,
                ..of(soybean.id())
            },
        )
        .await;

        assert_eq!((own.quantity, own.count), (1_000, 1));
        assert_eq!((producer_only.quantity, producer_only.count), (2_000, 1));
        assert_eq!((hidden.quantity, hidden.count), (3_000, 3));
    }

    #[tokio::test]
    async fn requires_a_product() {
        let result = TotalStockBalancesUseCase::new(FakeInventory::new())
            .handle(&owner(Uuid::now_v7()), TotalStockBalancesRequest::default())
            .await;

        assert_eq!(invalid_field(&result), Some("product_id"));
    }

    #[tokio::test]
    async fn refuses_own_stock_with_an_owner() {
        let result = TotalStockBalancesUseCase::new(FakeInventory::new())
            .handle(
                &owner(Uuid::now_v7()),
                TotalStockBalancesRequest {
                    own_stock: true,
                    owner_id: Some(Uuid::now_v7()),
                    ..of(Uuid::now_v7())
                },
            )
            .await;

        assert_eq!(invalid_field(&result), Some("own_stock"));
    }

    #[tokio::test]
    async fn requires_stock_balance_read() {
        let result = TotalStockBalancesUseCase::new(FakeInventory::new())
            .handle(
                &restricted(Uuid::now_v7(), &["movement:read"]),
                of(Uuid::now_v7()),
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
