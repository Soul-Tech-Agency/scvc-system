use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::HarvestRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Harvest;

pub(crate) struct PurgeHarvestRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgeHarvestResponse {
    pub(crate) data: Harvest,
}

pub(crate) struct PurgeHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl PurgeHarvestUseCase {
    pub(crate) fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgeHarvestRequest,
    ) -> Result<PurgeHarvestResponse, UseCaseError> {
        actor.require_owner()?;

        let harvest = self
            .harvest_repository
            .find_including_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;

        let action =
            ActionPerformed::new(actor, "inventory.harvest.purge", "harvest", harvest.id())
                .before(snapshot(&harvest));
        accepted(self.harvest_repository.purge(&harvest, &action).await?)?;

        Ok(PurgeHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::Movement;
    use crate::enterprise::entities::harvest::tests::soybean_2025;
    use crate::enterprise::entities::movement::tests::{draft, line};

    #[tokio::test]
    async fn purges_an_unused_harvest_only_as_owner() {
        let fake = FakeInventory::new();
        let harvest = soybean_2025(Uuid::now_v7());
        fake.add_harvest(harvest.clone());
        let usecase = PurgeHarvestUseCase::new(fake.clone());

        let forbidden = usecase
            .handle(
                &restricted(harvest.company_id(), &["harvest:delete"]),
                PurgeHarvestRequest { id: harvest.id() },
            )
            .await;
        usecase
            .handle(
                &owner(harvest.company_id()),
                PurgeHarvestRequest { id: harvest.id() },
            )
            .await
            .unwrap();

        assert!(is_forbidden(&forbidden));
        assert!(fake.harvest(harvest.id()).is_none());
    }

    #[tokio::test]
    async fn a_harvest_used_in_a_line_or_as_used_in_is_in_use() {
        let fake = FakeInventory::new();
        let harvest = soybean_2025(Uuid::now_v7());
        let used_in = soybean_2025(Uuid::now_v7());
        fake.add_harvest(harvest.clone());
        fake.add_harvest(used_in.clone());
        let mut grain_line = line(harvest.company_id(), Uuid::now_v7(), 5);
        grain_line.harvest_id = Some(harvest.id());
        let mut exit = draft(
            MovementKind::Exit,
            vec![line(used_in.company_id(), Uuid::now_v7(), -5)],
        );
        exit.used_in_harvest_id = Some(used_in.id());
        fake.state().movements.extend([
            Movement::new(draft(MovementKind::Entry, vec![grain_line]), Utc::now()).unwrap(),
            Movement::new(exit, Utc::now()).unwrap(),
        ]);
        let usecase = PurgeHarvestUseCase::new(fake.clone());

        let in_line = usecase
            .handle(
                &owner(harvest.company_id()),
                PurgeHarvestRequest { id: harvest.id() },
            )
            .await;
        let in_used_in = usecase
            .handle(
                &owner(used_in.company_id()),
                PurgeHarvestRequest { id: used_in.id() },
            )
            .await;

        assert_eq!(rule_code(&in_line), Some("harvest_in_use"));
        assert_eq!(rule_code(&in_used_in), Some("harvest_in_use"));
    }
}
