use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{HarvestCost, HarvestRepository};

pub(crate) struct HarvestCostsRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct HarvestCosts {
    pub(crate) items: Vec<HarvestCost>,
    pub(crate) total: i64,
}

pub(crate) struct HarvestCostsResponse {
    pub(crate) data: HarvestCosts,
}

pub(crate) struct HarvestCostsUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl HarvestCostsUseCase {
    pub(crate) fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub(crate) async fn handle(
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
            .harvest_repository
            .costs(actor.company_id(), harvest.id())
            .await?;
        let total = items.iter().map(|item| item.cost).sum();

        Ok(HarvestCostsResponse {
            data: HarvestCosts { items, total },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::Movement;
    use crate::enterprise::entities::harvest::tests::soybean_2025;
    use crate::enterprise::entities::movement::tests::{draft, line};

    #[tokio::test]
    async fn sums_the_exits_and_losses_used_in_the_harvest_minus_their_reversals() {
        let fake = FakeInventory::new();
        let harvest = soybean_2025(Uuid::now_v7());
        let company_id = harvest.company_id();
        fake.add_harvest(harvest.clone());
        let diesel = Uuid::now_v7();
        let mut exit_line = line(company_id, diesel, -1_200_000);
        exit_line.cost = -732_000;
        let mut exit = draft(MovementKind::Exit, vec![exit_line]);
        exit.used_in_harvest_id = Some(harvest.id());
        let mut loss_line = line(company_id, diesel, -100_000);
        loss_line.cost = -61_000;
        let mut loss = draft(MovementKind::Loss, vec![loss_line]);
        loss.reason = Some("Vazamento".into());
        loss.used_in_harvest_id = Some(harvest.id());
        let loss = Movement::new(loss, Utc::now()).unwrap();
        let reversal = loss.reversal(Utc::now());
        fake.state().movements.extend([
            Movement::new(exit, Utc::now()).unwrap(),
            loss,
            reversal,
            Movement::new(
                draft(MovementKind::Exit, vec![line(company_id, diesel, -5)]),
                Utc::now(),
            )
            .unwrap(),
        ]);
        let usecase = HarvestCostsUseCase::new(fake.clone());

        let costs = usecase
            .handle(&owner(company_id), HarvestCostsRequest { id: harvest.id() })
            .await
            .unwrap()
            .data;
        let forbidden = usecase
            .handle(
                &restricted(company_id, &[]),
                HarvestCostsRequest { id: harvest.id() },
            )
            .await;

        assert_eq!(
            costs.items,
            vec![HarvestCost {
                product_id: diesel,
                quantity: 1_200_000,
                cost: 732_000
            }]
        );
        assert_eq!(costs.total, 732_000);
        assert!(is_forbidden(&forbidden));
    }
}
