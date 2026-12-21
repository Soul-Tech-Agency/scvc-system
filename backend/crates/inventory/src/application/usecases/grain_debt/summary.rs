use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::grain_debt_repository::{
    GrainDebtRepository, ProductDebtTotals,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{LabelIds, Labels, load_labels};

pub struct GrainDebtSummaryRequest;

pub struct GrainDebtSummaryResponse {
    pub data: Vec<ProductDebtTotals>,
    pub labels: Labels,
}

pub struct GrainDebtSummaryUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl GrainDebtSummaryUseCase {
    pub fn new(
        grain_debt_repository: Arc<dyn GrainDebtRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
    ) -> Self {
        Self {
            grain_debt_repository,
            product_repository,
            harvest_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GrainDebtSummaryRequest,
    ) -> Result<GrainDebtSummaryResponse, UseCaseError> {
        actor.require("stock_balance:read")?;
        let company_id = actor.company_id();

        let mut data = self.grain_debt_repository.totals(company_id).await?;
        let labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            None,
            company_id,
            LabelIds {
                products: data.iter().map(|totals| totals.product_id).collect(),
                harvests: Vec::new(),
                partners: Vec::new(),
            },
        )
        .await?;
        data.sort_by_cached_key(|totals| {
            let name = labels
                .product(totals.product_id)
                .map(|product| product.name().to_lowercase());
            (name.is_none(), name, totals.product_id)
        });

        Ok(GrainDebtSummaryResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::grain_debt_repository::FakeGrainDebtRepository;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        diesel, member, owner, soybean, soybean_harvest, urea,
    };

    #[tokio::test]
    async fn totals_the_open_debts_and_the_whole_stock_of_each_product_with_a_debt_or_a_negative_total()
     {
        let company_id = Uuid::now_v7();
        let (soybean, urea, diesel) = (soybean(company_id), urea(company_id), diesel(company_id));
        let harvest = soybean_harvest(company_id).id();
        let (ana, bruno) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        let repository = FakeGrainDebtRepository::default()
            .with_balance((company_id, soybean.id(), ana, Some(harvest)), -600_000)
            .with_balance((company_id, soybean.id(), bruno, Some(harvest)), -400_000)
            .with_balance((company_id, soybean.id(), bruno, None), 2_000_000)
            .with_balance((company_id, soybean.id(), None, Some(harvest)), 300_000)
            .with_balance((company_id, urea.id(), ana, None), 50_000)
            .with_balance((company_id, urea.id(), None, None), -60_000)
            .with_balance((company_id, diesel.id(), None, None), 1_000)
            .with_balance((Uuid::now_v7(), soybean.id(), ana, Some(harvest)), -9);
        let usecase = GrainDebtSummaryUseCase::new(
            Arc::new(repository),
            Arc::new(FakeProductRepository::with(vec![
                soybean.clone(),
                urea.clone(),
                diesel,
            ])),
            Arc::new(FakeHarvestRepository::default()),
        );

        let response = usecase
            .handle(
                &member(company_id, &["stock_balance:read"]),
                GrainDebtSummaryRequest,
            )
            .await
            .unwrap();

        assert_eq!(
            response.data,
            [
                ProductDebtTotals {
                    product_id: soybean.id(),
                    open_quantity: 1_000_000,
                    system_total_quantity: 1_300_000,
                },
                ProductDebtTotals {
                    product_id: urea.id(),
                    open_quantity: 0,
                    system_total_quantity: -10_000,
                },
            ]
        );
        assert_eq!(
            response.labels.product(urea.id()).unwrap().name(),
            "Ureia 46%"
        );
    }

    #[tokio::test]
    async fn another_company_has_no_totals() {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let usecase = GrainDebtSummaryUseCase::new(
            Arc::new(FakeGrainDebtRepository::default().with_balance(
                (company_id, soybean.id(), Some(Uuid::now_v7()), None),
                -600_000,
            )),
            Arc::new(FakeProductRepository::with(vec![soybean])),
            Arc::new(FakeHarvestRepository::default()),
        );

        let response = usecase
            .handle(&owner(Uuid::now_v7()), GrainDebtSummaryRequest)
            .await
            .unwrap();

        assert!(response.data.is_empty());
    }

    #[tokio::test]
    async fn requires_stock_balance_read() {
        let company_id = Uuid::now_v7();
        let usecase = GrainDebtSummaryUseCase::new(
            Arc::new(FakeGrainDebtRepository::default()),
            Arc::new(FakeProductRepository::default()),
            Arc::new(FakeHarvestRepository::default()),
        );

        let result = usecase
            .handle(&member(company_id, &[]), GrainDebtSummaryRequest)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("stock_balance:read"))
        ));
    }
}
