use std::sync::Arc;

use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository, StockTotals};

pub(crate) struct TotalStockBalancesRequest {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) own_stock: bool,
    pub(crate) include_hidden: bool,
    pub(crate) negative: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StockBalanceTotals {
    pub(crate) product_id: Uuid,
    pub(crate) totals: StockTotals,
}

pub(crate) struct TotalStockBalancesResponse {
    pub(crate) data: StockBalanceTotals,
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
            data: StockBalanceTotals { product_id, totals },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{invalid_field, is_forbidden, owner, restricted};
    use crate::enterprise::entities::harvest::tests::soybean_2025;
    use crate::enterprise::entities::product::tests::{diesel, soybean};
    use crate::enterprise::entities::stock_balance::BalanceAddress;

    fn request(product_id: Option<Uuid>) -> TotalStockBalancesRequest {
        TotalStockBalancesRequest {
            product_id,
            owner_id: None,
            harvest_id: None,
            own_stock: false,
            include_hidden: false,
            negative: false,
        }
    }

    #[tokio::test]
    async fn sums_the_rows_the_list_would_return_for_one_product() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let mut removed_harvest = soybean_2025(company_id);
        removed_harvest.remove(chrono::Utc::now());
        fake.add_product(soybean.clone());
        fake.add_product(diesel.clone());
        fake.add_harvest(removed_harvest.clone());
        let at = |product_id, owner_id, harvest_id| BalanceAddress {
            company_id,
            product_id,
            owner_id,
            harvest_id,
        };
        let (producer, debtor) = (Uuid::now_v7(), Uuid::now_v7());
        fake.set_balance(at(soybean.id(), None, None), 100_000, 0);
        fake.set_balance(at(soybean.id(), Some(producer), None), 40_000, 0);
        fake.set_balance(at(soybean.id(), Some(debtor), None), -15_000, 0);
        fake.set_balance(at(soybean.id(), Some(Uuid::now_v7()), None), 0, 0);
        fake.set_balance(at(soybean.id(), None, Some(removed_harvest.id())), 7_000, 0);
        fake.set_balance(at(diesel.id(), None, None), 3_000_000, 1_830_000);
        fake.set_balance(
            BalanceAddress {
                company_id: Uuid::now_v7(),
                ..at(soybean.id(), None, None)
            },
            999,
            0,
        );
        let usecase = &TotalStockBalancesUseCase::new(fake.clone());
        let totals = |request| async move {
            usecase
                .handle(&owner(company_id), request)
                .await
                .unwrap()
                .data
                .totals
        };
        let of = |quantity, value, count| StockTotals {
            quantity,
            value,
            count,
        };

        assert_eq!(totals(request(Some(soybean.id()))).await, of(125_000, 0, 3));
        assert_eq!(
            totals(TotalStockBalancesRequest {
                include_hidden: true,
                ..request(Some(soybean.id()))
            })
            .await,
            of(132_000, 0, 5)
        );
        assert_eq!(
            totals(TotalStockBalancesRequest {
                negative: true,
                ..request(Some(soybean.id()))
            })
            .await,
            of(-15_000, 0, 1)
        );
        assert_eq!(
            totals(TotalStockBalancesRequest {
                own_stock: true,
                ..request(Some(soybean.id()))
            })
            .await,
            of(100_000, 0, 1)
        );
        assert_eq!(
            totals(TotalStockBalancesRequest {
                owner_id: Some(producer),
                ..request(Some(soybean.id()))
            })
            .await,
            of(40_000, 0, 1)
        );
        assert_eq!(
            totals(request(Some(diesel.id()))).await,
            of(3_000_000, 1_830_000, 1)
        );
        assert_eq!(totals(request(Some(Uuid::now_v7()))).await, of(0, 0, 0));
    }

    #[tokio::test]
    async fn requires_a_product_refuses_own_stock_with_an_owner_and_needs_the_permission() {
        let company_id = Uuid::now_v7();
        let usecase = TotalStockBalancesUseCase::new(FakeInventory::new());

        let missing = usecase.handle(&owner(company_id), request(None)).await;
        let both = usecase
            .handle(
                &owner(company_id),
                TotalStockBalancesRequest {
                    own_stock: true,
                    owner_id: Some(Uuid::now_v7()),
                    ..request(Some(Uuid::now_v7()))
                },
            )
            .await;
        let denied = usecase
            .handle(
                &restricted(company_id, &["movement:read"]),
                request(Some(Uuid::now_v7())),
            )
            .await;

        assert_eq!(invalid_field(&missing), Some("product_id"));
        assert_eq!(invalid_field(&both), Some("own_stock"));
        assert!(is_forbidden(&denied));
    }
}
