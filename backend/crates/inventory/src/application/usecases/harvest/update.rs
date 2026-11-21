use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::HarvestRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Harvest;
use crate::enterprise::value_objects::rules::harvest_name_in_use;

pub(crate) struct UpdateHarvestRequest {
    pub(crate) id: Uuid,
    pub(crate) name: Option<String>,
    pub(crate) starts_on: Option<NaiveDate>,
    pub(crate) ends_on: Option<NaiveDate>,
}

pub(crate) struct UpdateHarvestResponse {
    pub(crate) data: Harvest,
}

pub(crate) struct UpdateHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl UpdateHarvestUseCase {
    pub(crate) fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateHarvestRequest,
    ) -> Result<UpdateHarvestResponse, UseCaseError> {
        actor.require("harvest:update")?;

        let mut harvest = self
            .harvest_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;
        let before = snapshot(&harvest);
        let name = request.name.unwrap_or_else(|| harvest.name().to_string());
        harvest.update(
            &name,
            request.starts_on.unwrap_or(harvest.starts_on()),
            request.ends_on.unwrap_or(harvest.ends_on()),
        )?;
        if self
            .harvest_repository
            .exists_name(actor.company_id(), harvest.name(), Some(harvest.id()))
            .await?
        {
            return Err(harvest_name_in_use().into());
        }

        let action =
            ActionPerformed::new(actor, "inventory.harvest.update", "harvest", harvest.id())
                .before(before)
                .after(snapshot(&harvest));
        accepted(self.harvest_repository.update(&harvest, &action).await?)?;

        Ok(UpdateHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{invalid_field, owner, rule_code};
    use crate::enterprise::entities::harvest::tests::{date, soybean_2025};
    use crate::enterprise::value_objects::Crop;

    fn request(harvest: &Harvest, starts_on: &str, ends_on: &str) -> UpdateHarvestRequest {
        UpdateHarvestRequest {
            id: harvest.id(),
            name: None,
            starts_on: Some(date(starts_on)),
            ends_on: Some(date(ends_on)),
        }
    }

    #[tokio::test]
    async fn changes_the_dates_unless_they_overlap_another_harvest_of_the_crop() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let harvest = soybean_2025(company_id);
        let next = Harvest::new(
            company_id,
            "Soja 2026/27",
            Crop::Soybean,
            date("2026-09-01"),
            date("2027-04-30"),
        )
        .unwrap();
        fake.add_harvest(harvest.clone());
        fake.add_harvest(next);
        let usecase = UpdateHarvestUseCase::new(fake.clone());

        let moved = usecase
            .handle(
                &owner(company_id),
                request(&harvest, "2025-08-01", "2026-05-31"),
            )
            .await
            .unwrap()
            .data;
        let overlap = usecase
            .handle(
                &owner(company_id),
                request(&harvest, "2025-08-01", "2026-09-01"),
            )
            .await;
        let inverted = usecase
            .handle(
                &owner(company_id),
                request(&harvest, "2026-01-02", "2026-01-01"),
            )
            .await;

        assert_eq!(moved.ends_on(), date("2026-05-31"));
        assert_eq!(rule_code(&overlap), Some("harvest_overlap"));
        assert_eq!(invalid_field(&inverted), Some("ends_on"));
        assert_eq!(
            fake.harvest(harvest.id()).unwrap().ends_on(),
            date("2026-05-31")
        );
    }
}
