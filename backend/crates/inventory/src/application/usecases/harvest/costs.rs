use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{MovementRepository, UsedItem};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{LabelIds, Labels, load_labels};
use crate::enterprise::entities::harvest::Harvest;

pub struct HarvestCostsRequest {
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestCosts {
    pub harvest: Harvest,
    pub items: Vec<UsedItem>,
    pub total: i64,
}

pub struct HarvestCostsResponse {
    pub data: HarvestCosts,
    pub labels: Labels,
}

pub struct HarvestCostsUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
}

impl HarvestCostsUseCase {
    pub fn new(
        harvest_repository: Arc<dyn HarvestRepository>,
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
    ) -> Self {
        Self {
            harvest_repository,
            movement_repository,
            product_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: HarvestCostsRequest,
    ) -> Result<HarvestCostsResponse, UseCaseError> {
        actor.require("harvest:read")?;

        let harvest = self
            .harvest_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;
        let items = self
            .movement_repository
            .used_in(actor.company_id(), harvest.id())
            .await?;
        let labels = load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            None,
            actor.company_id(),
            LabelIds {
                products: items.iter().map(|item| item.product_id).collect(),
                harvests: Vec::new(),
                partners: Vec::new(),
            },
        )
        .await?;
        let items: Vec<UsedItem> = items
            .into_iter()
            .filter(|item| {
                labels
                    .product(item.product_id)
                    .is_none_or(|product| !product.is_grain())
            })
            .collect();
        let total = items.iter().map(|item| i128::from(item.cost)).sum::<i128>();

        Ok(HarvestCostsResponse {
            data: HarvestCosts {
                harvest,
                total: i64::try_from(total).unwrap_or(i64::MAX),
                items,
            },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, member, soybean_harvest, urea};
    use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;

    fn used(product: &Product, harvest_id: Option<Uuid>, quantity: i64, cost: i64) -> Movement {
        Movement::new(MovementDraft {
            company_id: product.company_id(),
            kind: MovementKind::Exit,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: harvest_id,
            occurred_at: Utc::now(),
            lines: vec![MovementLine::new(
                product.company_id(),
                product.id(),
                None,
                None,
                -quantity,
                LineCost::Known(-cost),
            )],
        })
        .unwrap()
    }

    #[tokio::test]
    async fn sums_the_exits_used_in_the_harvest_per_product_minus_their_reversals() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let diesel = diesel(company_id);
        let urea = urea(company_id);
        let first = used(&diesel, Some(harvest.id()), 1_200_000, 732_000);
        let reversed = used(&diesel, Some(harvest.id()), 100_000, 61_000);
        let reversal = Movement::reversal(&reversed, Utc::now()).unwrap();
        let movements = FakeMovementRepository::default()
            .with_movement(first)
            .with_movement(reversed)
            .with_movement(reversal)
            .with_movement(used(&urea, Some(harvest.id()), 5_000_000, 1_100_000))
            .with_movement(used(&urea, None, 1_000, 220))
            .with_movement(used(&urea, Some(Uuid::now_v7()), 1_000, 220));
        let usecase = HarvestCostsUseCase::new(
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(movements),
            Arc::new(FakeProductRepository::with(vec![
                diesel.clone(),
                urea.clone(),
            ])),
        );

        let response = usecase
            .handle(
                &member(company_id, &["harvest:read"]),
                HarvestCostsRequest { id: harvest.id() },
            )
            .await
            .unwrap();

        let mut items = response.data.items.clone();
        items.sort_by_key(|item| item.cost);
        assert_eq!(
            items,
            [
                UsedItem {
                    product_id: diesel.id(),
                    quantity: 1_200_000,
                    cost: 732_000
                },
                UsedItem {
                    product_id: urea.id(),
                    quantity: 5_000_000,
                    cost: 1_100_000
                },
            ]
        );
        assert_eq!(response.data.total, 1_832_000);
        assert_eq!(
            response.labels.product(diesel.id()).unwrap().name(),
            "Diesel S10"
        );
    }

    #[tokio::test]
    async fn a_harvest_nothing_was_used_in_costs_zero() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let usecase = HarvestCostsUseCase::new(
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakeMovementRepository::default()),
            Arc::new(FakeProductRepository::default()),
        );

        let costs = usecase
            .handle(
                &member(company_id, &["harvest:read"]),
                HarvestCostsRequest { id: harvest.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(costs.items.is_empty());
        assert_eq!(costs.total, 0);
    }

    #[tokio::test]
    async fn a_harvest_of_another_company_is_not_found() {
        let harvest = soybean_harvest(Uuid::now_v7());
        let usecase = HarvestCostsUseCase::new(
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakeMovementRepository::default()),
            Arc::new(FakeProductRepository::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["harvest:read"]),
                    HarvestCostsRequest { id: harvest.id() }
                )
                .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
    }

    #[tokio::test]
    async fn requires_harvest_read() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let usecase = HarvestCostsUseCase::new(
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakeMovementRepository::default()),
            Arc::new(FakeProductRepository::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["movement:read"]),
                    HarvestCostsRequest { id: harvest.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("harvest:read"))
        ));
    }
}
