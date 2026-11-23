use std::sync::Arc;

use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository};
use crate::enterprise::entities::StockBalance;

pub(crate) struct ListStockBalancesRequest {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) category: Option<String>,
    pub(crate) subcategory: Option<String>,
    pub(crate) own_stock: bool,
    pub(crate) include_hidden: bool,
    pub(crate) negative: bool,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListStockBalancesResponse {
    pub(crate) data: Vec<StockBalance>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListStockBalancesUseCase {
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
}

impl ListStockBalancesUseCase {
    pub(crate) fn new(stock_balance_repository: Arc<dyn StockBalanceRepository>) -> Self {
        Self {
            stock_balance_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListStockBalancesRequest,
    ) -> Result<ListStockBalancesResponse, UseCaseError> {
        actor.require("stock_balance:read")?;

        if request.own_stock && request.owner_id.is_some() {
            return Err(DomainError::invalid(
                "own_stock",
                "Escolha um parceiro ou o estoque próprio, não os dois.",
            )
            .into());
        }
        let filter = StockBalanceFilter {
            product_id: request.product_id,
            owner_id: request.owner_id,
            harvest_id: request.harvest_id,
            category: request.category,
            subcategory: request.subcategory,
            own_stock: request.own_stock,
            include_hidden: request.include_hidden,
            negative: request.negative,
        };
        let page = self
            .stock_balance_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListStockBalancesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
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

    fn request(category: Option<&str>) -> ListStockBalancesRequest {
        ListStockBalancesRequest {
            product_id: None,
            owner_id: None,
            harvest_id: None,
            category: category.map(str::to_string),
            subcategory: None,
            own_stock: false,
            include_hidden: false,
            negative: false,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_the_company_balances_with_value_and_average_cost() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let soybean = soybean(company_id);
        fake.add_product(diesel.clone());
        fake.add_product(soybean.clone());
        let at = |product_id| BalanceAddress {
            company_id,
            product_id,
            owner_id: None,
            harvest_id: None,
        };
        fake.set_balance(at(diesel.id()), 3_000_000, 1_830_000);
        fake.set_balance(at(soybean.id()), 1_000, 0);
        let usecase = ListStockBalancesUseCase::new(fake.clone());

        let fuel = usecase
            .handle(
                &restricted(company_id, &["stock_balance:read"]),
                request(Some("fuel")),
            )
            .await
            .unwrap();
        let all = usecase
            .handle(&owner(company_id), request(None))
            .await
            .unwrap();
        let other = usecase
            .handle(&owner(Uuid::now_v7()), request(None))
            .await
            .unwrap();

        assert_eq!(fuel.data.len(), 1);
        assert_eq!(fuel.data[0].value, 1_830_000);
        assert_eq!(fuel.data[0].average_cost(), Some(610));
        assert_eq!(all.meta.total, 2);
        assert!(other.data.is_empty());
    }

    #[tokio::test]
    async fn own_stock_keeps_only_the_company_own_balances_and_refuses_an_owner() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let producer_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        fake.add_product(soybean.clone());
        let at = |owner_id| BalanceAddress {
            company_id,
            product_id: soybean.id(),
            owner_id,
            harvest_id: None,
        };
        fake.set_balance(at(None), 1_000, 0);
        fake.set_balance(at(Some(producer_id)), 2_000, 0);
        let usecase = ListStockBalancesUseCase::new(fake.clone());

        let own = usecase
            .handle(
                &owner(company_id),
                ListStockBalancesRequest {
                    own_stock: true,
                    ..request(None)
                },
            )
            .await
            .unwrap();
        let both = usecase
            .handle(
                &owner(company_id),
                ListStockBalancesRequest {
                    own_stock: true,
                    owner_id: Some(producer_id),
                    ..request(None)
                },
            )
            .await;

        assert_eq!(own.meta.total, 1);
        assert_eq!(own.data[0].owner_id, None);
        assert_eq!(own.data[0].quantity, 1_000);
        assert_eq!(invalid_field(&both), Some("own_stock"));
    }

    #[tokio::test]
    async fn own_stock_false_with_an_owner_filters_only_by_the_owner() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let producer_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        fake.add_product(soybean.clone());
        let at = |owner_id| BalanceAddress {
            company_id,
            product_id: soybean.id(),
            owner_id,
            harvest_id: None,
        };
        fake.set_balance(at(None), 1_000, 0);
        fake.set_balance(at(Some(producer_id)), 2_000, 0);

        let response = ListStockBalancesUseCase::new(fake.clone())
            .handle(
                &owner(company_id),
                ListStockBalancesRequest {
                    own_stock: false,
                    owner_id: Some(producer_id),
                    ..request(None)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 1);
        assert_eq!(response.data[0].owner_id, Some(producer_id));
    }

    #[tokio::test]
    async fn hides_zero_balances_and_removed_products_or_harvests_unless_asked() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let mut removed_product = diesel(company_id);
        removed_product.remove(chrono::Utc::now());
        let mut removed_harvest = soybean_2025(company_id);
        removed_harvest.remove(chrono::Utc::now());
        fake.add_product(soybean.clone());
        fake.add_product(removed_product.clone());
        fake.add_harvest(removed_harvest.clone());
        let at = |product_id, owner_id, harvest_id| BalanceAddress {
            company_id,
            product_id,
            owner_id,
            harvest_id,
        };
        fake.set_balance(at(soybean.id(), None, None), 1_000, 0);
        fake.set_balance(at(soybean.id(), Some(Uuid::now_v7()), None), 0, 0);
        fake.set_balance(at(soybean.id(), None, Some(removed_harvest.id())), 500, 0);
        fake.set_balance(at(removed_product.id(), None, None), 300, 0);
        let usecase = ListStockBalancesUseCase::new(fake.clone());

        let shown = usecase
            .handle(&owner(company_id), request(None))
            .await
            .unwrap();
        let all = usecase
            .handle(
                &owner(company_id),
                ListStockBalancesRequest {
                    include_hidden: true,
                    ..request(None)
                },
            )
            .await
            .unwrap();

        assert_eq!(shown.meta.total, 1);
        assert_eq!(shown.data[0].quantity, 1_000);
        assert_eq!(all.meta.total, 4);
    }

    #[tokio::test]
    async fn lists_negative_balances_by_default_and_only_them_when_negative() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        fake.add_product(soybean.clone());
        let at = |owner_id| BalanceAddress {
            company_id,
            product_id: soybean.id(),
            owner_id,
            harvest_id: None,
        };
        let debtor = Uuid::now_v7();
        fake.set_balance(at(None), 1_000, 0);
        fake.set_balance(at(Some(debtor)), -6_000, 0);
        fake.set_balance(at(Some(Uuid::now_v7())), 0, 0);
        let other_company = Uuid::now_v7();
        fake.set_balance(
            BalanceAddress {
                company_id: other_company,
                ..at(Some(debtor))
            },
            -1,
            0,
        );
        let usecase = ListStockBalancesUseCase::new(fake.clone());

        let shown = usecase
            .handle(&owner(company_id), request(None))
            .await
            .unwrap();
        let negative = usecase
            .handle(
                &owner(company_id),
                ListStockBalancesRequest {
                    negative: true,
                    ..request(None)
                },
            )
            .await
            .unwrap();

        assert_eq!(shown.meta.total, 2);
        assert_eq!(negative.meta.total, 1);
        assert_eq!(negative.data[0].owner_id, Some(debtor));
        assert_eq!(negative.data[0].quantity, -6_000);
        assert_eq!(negative.data[0].average_cost(), None);
    }

    #[tokio::test]
    async fn requires_stock_balance_read() {
        let result = ListStockBalancesUseCase::new(FakeInventory::new())
            .handle(
                &restricted(Uuid::now_v7(), &["movement:read"]),
                request(None),
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
