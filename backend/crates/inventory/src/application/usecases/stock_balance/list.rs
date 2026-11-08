use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::scope::{HarvestScope, OwnerScope};
use crate::application::repositories::traits::stock_balance_repository::{
    StockBalanceFilter, StockBalanceRepository,
};
use crate::application::usecases::{CategoryFilter, LabelIds, Labels, load_labels};
use crate::enterprise::entities::stock_balance::StockBalance;

pub struct ListStockBalancesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub product_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub company_stock: bool,
    pub harvest_id: Option<Uuid>,
    pub without_harvest: bool,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub include_zero: bool,
    pub negative: bool,
}

pub struct ListStockBalancesResponse {
    pub data: Vec<StockBalance>,
    pub labels: Labels,
    pub meta: PageMeta,
}

pub struct ListStockBalancesUseCase {
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl ListStockBalancesUseCase {
    pub fn new(
        stock_balance_repository: Arc<dyn StockBalanceRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            stock_balance_repository,
            product_repository,
            harvest_repository,
            partner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListStockBalancesRequest,
    ) -> Result<ListStockBalancesResponse, UseCaseError> {
        actor.require("stock_balance:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let categories =
            CategoryFilter::new(request.category.as_deref(), request.subcategory.as_deref())?;
        let filter = StockBalanceFilter {
            product_id: request.product_id,
            owner: OwnerScope::new(request.owner_id, request.company_stock)?,
            harvest: HarvestScope::new(request.harvest_id, request.without_harvest)?,
            category: categories.category,
            subcategory: categories.subcategory,
            include_zero: request.include_zero,
            negative: request.negative,
        };

        let balances = self
            .stock_balance_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            Some(self.partner_directory.as_ref()),
            actor.company_id(),
            LabelIds {
                products: balances
                    .items
                    .iter()
                    .map(StockBalance::product_id)
                    .collect(),
                harvests: balances
                    .items
                    .iter()
                    .filter_map(StockBalance::harvest_id)
                    .collect(),
                partners: balances
                    .items
                    .iter()
                    .filter_map(StockBalance::owner_id)
                    .collect(),
            },
        )
        .await?;

        Ok(ListStockBalancesResponse {
            data: balances.items,
            labels,
            meta: PageMeta::new(&page, balances.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, member, soybean, soybean_harvest};
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::product::Product;

    struct Stock {
        company_id: Uuid,
        soybean: Product,
        diesel: Product,
        harvest: Harvest,
        joao: Uuid,
        usecase: ListStockBalancesUseCase,
    }

    fn stock() -> Stock {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let harvest = soybean_harvest(company_id);
        let joao = Uuid::now_v7();
        let balances = FakeMovementRepository::default()
            .with_products(&[soybean.clone(), diesel.clone()])
            .with_balance(
                (company_id, soybean.id(), Some(joao), Some(harvest.id())),
                12_500_000,
                0,
            )
            .with_balance((company_id, soybean.id(), None, None), 3_000_000, 0)
            .with_balance((company_id, diesel.id(), None, None), 3_000_000, 1_830_000)
            .with_balance((company_id, diesel.id(), Some(joao), None), 0, 0)
            .with_balance((company_id, soybean.id(), Some(joao), None), -400_000, 0)
            .with_balance((Uuid::now_v7(), diesel.id(), None, None), 5, 5)
            .with_balance((Uuid::now_v7(), soybean.id(), Some(joao), None), -7, 0);
        let usecase = ListStockBalancesUseCase::new(
            Arc::new(balances),
            Arc::new(FakeProductRepository::with(vec![
                soybean.clone(),
                diesel.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(company_id, joao, "João da Silva")),
        );
        Stock {
            company_id,
            soybean,
            diesel,
            harvest,
            joao,
            usecase,
        }
    }

    fn request() -> ListStockBalancesRequest {
        ListStockBalancesRequest {
            page: None,
            per_page: None,
            product_id: None,
            owner_id: None,
            company_stock: false,
            harvest_id: None,
            without_harvest: false,
            category: None,
            subcategory: None,
            include_zero: false,
            negative: false,
        }
    }

    async fn list(stock: &Stock, request: ListStockBalancesRequest) -> ListStockBalancesResponse {
        stock
            .usecase
            .handle(&member(stock.company_id, &["stock_balance:read"]), request)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn lists_the_company_balances_hiding_the_zero_ones_with_their_labels() {
        let stock = stock();

        let response = list(&stock, request()).await;

        assert_eq!(response.meta.total, 4);
        assert!(response.data.iter().all(|balance| balance.quantity() != 0));
        assert_eq!(response.labels.partner(stock.joao), Some("João da Silva"));
        assert_eq!(
            response.labels.product(stock.diesel.id()).unwrap().name(),
            "Diesel S10"
        );
        assert_eq!(
            response.labels.harvest(stock.harvest.id()).unwrap().name(),
            "Soja 2025/26"
        );
    }

    #[tokio::test]
    async fn the_negative_filter_keeps_only_the_companys_balances_below_zero() {
        let stock = stock();

        let negative = list(
            &stock,
            ListStockBalancesRequest {
                negative: true,
                ..request()
            },
        )
        .await;
        let own = list(
            &stock,
            ListStockBalancesRequest {
                negative: true,
                company_stock: true,
                ..request()
            },
        )
        .await;

        assert_eq!(negative.meta.total, 1);
        assert_eq!(negative.data[0].quantity(), -400_000);
        assert!(negative.data[0].is_negative());
        assert_eq!(negative.data[0].company_id(), stock.company_id);
        assert_eq!(own.meta.total, 0);
    }

    #[tokio::test]
    async fn shows_the_zero_balances_when_asked() {
        let stock = stock();

        let response = list(
            &stock,
            ListStockBalancesRequest {
                include_zero: true,
                ..request()
            },
        )
        .await;

        assert_eq!(response.meta.total, 5);
    }

    #[tokio::test]
    async fn filters_the_company_stock_and_the_stock_without_harvest() {
        let stock = stock();

        let own = list(
            &stock,
            ListStockBalancesRequest {
                company_stock: true,
                ..request()
            },
        )
        .await;
        let without = list(
            &stock,
            ListStockBalancesRequest {
                without_harvest: true,
                ..request()
            },
        )
        .await;

        assert!(own.data.iter().all(|balance| balance.owner_id().is_none()));
        assert_eq!(own.meta.total, 2);
        assert!(
            without
                .data
                .iter()
                .all(|balance| balance.harvest_id().is_none())
        );
        assert_eq!(without.meta.total, 3);
    }

    #[tokio::test]
    async fn filters_by_product_owner_harvest_and_category() {
        let stock = stock();

        let by_owner = list(
            &stock,
            ListStockBalancesRequest {
                owner_id: Some(stock.joao),
                ..request()
            },
        )
        .await;
        let by_harvest = list(
            &stock,
            ListStockBalancesRequest {
                harvest_id: Some(stock.harvest.id()),
                ..request()
            },
        )
        .await;
        let by_product = list(
            &stock,
            ListStockBalancesRequest {
                product_id: Some(stock.soybean.id()),
                ..request()
            },
        )
        .await;
        let by_category = list(
            &stock,
            ListStockBalancesRequest {
                category: Some("fuel".to_string()),
                ..request()
            },
        )
        .await;

        assert_eq!(by_owner.meta.total, 2);
        assert_eq!(by_harvest.meta.total, 1);
        assert_eq!(by_product.meta.total, 3);
        assert_eq!(by_category.data[0].product_id(), stock.diesel.id());
        assert_eq!(by_category.meta.total, 1);
    }

    #[tokio::test]
    async fn rejects_an_owner_together_with_the_company_stock() {
        let stock = stock();

        assert!(matches!(
            stock
                .usecase
                .handle(
                    &member(stock.company_id, &["stock_balance:read"]),
                    ListStockBalancesRequest {
                        owner_id: Some(stock.joao),
                        company_stock: true,
                        ..request()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "company_stock",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_stock_balance_read() {
        let stock = stock();

        assert!(matches!(
            stock
                .usecase
                .handle(&member(stock.company_id, &["movement:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("stock_balance:read"))
        ));
    }

    #[tokio::test]
    async fn shows_the_stock_of_removed_products_and_harvests_with_their_names() {
        let company_id = Uuid::now_v7();
        let mut diesel = diesel(company_id);
        let mut soybean = soybean(company_id);
        let mut harvest = soybean_harvest(company_id);
        diesel.remove();
        soybean.remove();
        harvest.remove();
        let joao = Uuid::now_v7();
        let balances = FakeMovementRepository::default()
            .with_products(&[diesel.clone(), soybean.clone()])
            .with_balance((company_id, diesel.id(), None, None), 1_000, 600)
            .with_balance(
                (company_id, soybean.id(), Some(joao), Some(harvest.id())),
                50,
                0,
            )
            .with_balance((company_id, soybean.id(), None, None), 0, 0);
        let usecase = ListStockBalancesUseCase::new(
            Arc::new(balances),
            Arc::new(FakeProductRepository::with(vec![
                diesel.clone(),
                soybean.clone(),
            ])),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(company_id, joao, "João da Silva")),
        );
        let actor = member(company_id, &["stock_balance:read"]);

        let shown = usecase.handle(&actor, request()).await.unwrap();
        let with_zeros = usecase
            .handle(
                &actor,
                ListStockBalancesRequest {
                    include_zero: true,
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(shown.meta.total, 2);
        assert_eq!(
            shown.labels.product(diesel.id()).unwrap().name(),
            "Diesel S10"
        );
        assert_eq!(shown.labels.product(soybean.id()).unwrap().name(), "Soja");
        assert_eq!(
            shown.labels.harvest(harvest.id()).unwrap().name(),
            "Soja 2025/26"
        );
        assert_eq!(shown.labels.partner(joao), Some("João da Silva"));
        assert_eq!(with_zeros.meta.total, 3);
    }
}
