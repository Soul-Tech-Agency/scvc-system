use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};

use super::snapshot;
use crate::application::repositories::HarvestRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Harvest;
use crate::enterprise::value_objects::Crop;
use crate::enterprise::value_objects::rules::harvest_name_in_use;

pub(crate) struct RegisterHarvestRequest {
    pub(crate) name: String,
    pub(crate) crop: String,
    pub(crate) starts_on: NaiveDate,
    pub(crate) ends_on: NaiveDate,
}

pub(crate) struct RegisterHarvestResponse {
    pub(crate) data: Harvest,
}

pub(crate) struct RegisterHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

pub(crate) fn parse_crop(value: &str) -> Result<Crop, DomainError> {
    Crop::parse(value).ok_or_else(|| DomainError::invalid("crop", "Cultura inválida."))
}

impl RegisterHarvestUseCase {
    pub(crate) fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterHarvestRequest,
    ) -> Result<RegisterHarvestResponse, UseCaseError> {
        actor.require("harvest:create")?;

        let harvest = Harvest::new(
            actor.company_id(),
            &request.name,
            parse_crop(&request.crop)?,
            request.starts_on,
            request.ends_on,
        )?;
        if self
            .harvest_repository
            .exists_name(actor.company_id(), harvest.name(), None)
            .await?
        {
            return Err(harvest_name_in_use().into());
        }

        let action =
            ActionPerformed::new(actor, "inventory.harvest.register", "harvest", harvest.id())
                .after(snapshot(&harvest));
        accepted(self.harvest_repository.register(&harvest, &action).await?)?;

        Ok(RegisterHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{
        invalid_field, is_forbidden, owner, restricted, rule_code,
    };
    use crate::enterprise::entities::harvest::tests::{date, soybean_2025};

    fn request(name: &str, crop: &str, starts_on: &str, ends_on: &str) -> RegisterHarvestRequest {
        RegisterHarvestRequest {
            name: name.into(),
            crop: crop.into(),
            starts_on: date(starts_on),
            ends_on: date(ends_on),
        }
    }

    #[tokio::test]
    async fn registers_a_harvest() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();

        let harvest = RegisterHarvestUseCase::new(fake.clone())
            .handle(
                &restricted(company_id, &["harvest:create"]),
                request("Milho 2026", "corn", "2026-01-01", "2026-06-30"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(harvest.crop(), Crop::Corn);
        assert!(fake.harvest(harvest.id()).is_some());
        assert_eq!(fake.actions()[0].action, "inventory.harvest.register");
    }

    #[tokio::test]
    async fn rejects_an_overlap_of_the_same_crop_but_not_of_another() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        fake.add_harvest(soybean_2025(company_id));
        let usecase = RegisterHarvestUseCase::new(fake.clone());

        let overlap = usecase
            .handle(
                &owner(company_id),
                request("Soja safrinha", "soybean", "2026-04-30", "2026-07-31"),
            )
            .await;
        let corn = usecase
            .handle(
                &owner(company_id),
                request("Milho", "corn", "2026-01-01", "2026-03-31"),
            )
            .await;

        assert_eq!(rule_code(&overlap), Some("harvest_overlap"));
        assert!(corn.is_ok());
    }

    #[tokio::test]
    async fn rejects_a_name_in_use_an_unknown_crop_and_a_missing_permission() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        fake.add_harvest(soybean_2025(company_id));
        let usecase = RegisterHarvestUseCase::new(fake.clone());

        let taken = usecase
            .handle(
                &owner(company_id),
                request("Soja 2025/26", "corn", "2030-01-01", "2030-02-01"),
            )
            .await;
        let crop = usecase
            .handle(
                &owner(company_id),
                request("X", "banana", "2030-01-01", "2030-02-01"),
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company_id, &["harvest:read"]),
                request("Y", "corn", "2030-01-01", "2030-02-01"),
            )
            .await;

        assert_eq!(rule_code(&taken), Some("name_in_use"));
        assert_eq!(invalid_field(&crop), Some("crop"));
        assert!(is_forbidden(&forbidden));
    }
}
