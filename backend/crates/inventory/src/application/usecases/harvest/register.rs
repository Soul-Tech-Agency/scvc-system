use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{NAME_IN_USE, check_overlap, harvest_json};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::harvest_season::HarvestSeason;

pub struct RegisterHarvestRequest {
    pub name: String,
    pub crop: String,
    pub season: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}

pub struct RegisterHarvestResponse {
    pub data: Harvest,
}

pub struct RegisterHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl RegisterHarvestUseCase {
    pub fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterHarvestRequest,
    ) -> Result<RegisterHarvestResponse, UseCaseError> {
        actor.require("harvest:create")?;

        let mut harvest = Harvest::new(
            actor.company_id(),
            &request.name,
            request.crop.parse::<Crop>()?,
            request.starts_on,
            request.ends_on,
        )?;
        harvest.change_season(
            request
                .season
                .as_deref()
                .map(str::parse::<HarvestSeason>)
                .transpose()?,
        );
        if self
            .harvest_repository
            .name_taken(actor.company_id(), harvest.name(), None)
            .await?
        {
            return Err(conflict("harvest_name_in_use", NAME_IN_USE));
        }
        check_overlap(self.harvest_repository.as_ref(), &harvest).await?;

        let action =
            ActionPerformed::new(actor, "inventory.harvest.register", "harvest", harvest.id())
                .after(harvest_json(&harvest));
        self.harvest_repository.register(&harvest, &action).await?;

        Ok(RegisterHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::usecases::fixtures::{date, harvest, member, owner, soybean_harvest};

    fn request(name: &str, crop: &str, starts_on: &str, ends_on: &str) -> RegisterHarvestRequest {
        RegisterHarvestRequest {
            name: name.to_string(),
            crop: crop.to_string(),
            season: None,
            starts_on: date(starts_on),
            ends_on: date(ends_on),
        }
    }

    #[tokio::test]
    async fn registers_a_harvest_in_the_active_company() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeHarvestRepository::default());

        let harvest = RegisterHarvestUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["harvest:create"]),
                request("Soja 2025/26", "soybean", "2025-09-01", "2026-04-30"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(harvest.company_id(), company_id);
        assert_eq!(repository.stored(harvest.id()), Some(harvest.clone()));
        assert_eq!(repository.actions()[0].action, "inventory.harvest.register");
    }

    #[tokio::test]
    async fn rejects_an_overlap_with_a_harvest_of_the_same_crop() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeHarvestRepository::with(vec![soybean_harvest(
            company_id,
        )]));

        match RegisterHarvestUseCase::new(repository.clone())
            .handle(
                &owner(company_id),
                request("Soja safrinha", "soybean", "2026-04-30", "2026-07-31"),
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "harvest_overlap");
                assert!(message.contains("Soja 2025/26"));
            }
            other => panic!("expected an overlap, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn harvests_of_different_crops_may_overlap() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeHarvestRepository::with(vec![soybean_harvest(
            company_id,
        )]));

        assert!(
            RegisterHarvestUseCase::new(repository)
                .handle(
                    &owner(company_id),
                    request("Milho 2026", "corn", "2026-01-01", "2026-07-31")
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn corn_safras_of_different_types_may_overlap_but_not_two_of_the_same_type() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeHarvestRepository::default());
        let usecase = RegisterHarvestUseCase::new(repository.clone());
        let typed = |name: &str, season: Option<&str>, starts_on: &str, ends_on: &str| {
            RegisterHarvestRequest {
                season: season.map(str::to_string),
                ..request(name, "corn", starts_on, ends_on)
            }
        };

        let summer = usecase
            .handle(
                &owner(company_id),
                typed(
                    "Milho verão 2025/26",
                    Some("first"),
                    "2025-09-01",
                    "2026-07-31",
                ),
            )
            .await
            .unwrap()
            .data;
        let second = usecase
            .handle(
                &owner(company_id),
                typed(
                    "Milho safrinha 2026",
                    Some("second"),
                    "2026-01-01",
                    "2026-08-31",
                ),
            )
            .await
            .unwrap()
            .data;
        let crossing = usecase
            .handle(
                &owner(company_id),
                typed(
                    "Milho safrinha tardio",
                    Some("second"),
                    "2026-08-01",
                    "2026-12-31",
                ),
            )
            .await;
        let untyped = usecase
            .handle(
                &owner(company_id),
                typed("Milho 2026", None, "2026-02-01", "2026-06-30"),
            )
            .await;

        assert_eq!(summer.season(), Some(HarvestSeason::First));
        assert_eq!(second.season(), Some(HarvestSeason::Second));
        match crossing {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "harvest_overlap");
                assert_eq!(
                    message,
                    "O período se sobrepõe ao da safra Milho safrinha 2026, da mesma cultura e do mesmo tipo."
                );
            }
            other => panic!("expected an overlap, got {:?}", other.err()),
        }
        assert!(untyped.is_ok());
        assert_eq!(
            repository.actions()[1].after.as_ref().unwrap()["season"],
            "second"
        );
    }

    #[tokio::test]
    async fn an_unknown_type_is_invalid() {
        assert!(matches!(
            RegisterHarvestUseCase::new(Arc::new(FakeHarvestRepository::default()))
                .handle(
                    &owner(Uuid::now_v7()),
                    RegisterHarvestRequest {
                        season: Some("safrinha".to_string()),
                        ..request("Milho", "corn", "2026-01-01", "2026-08-31")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "season",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_removed_harvest_or_another_company_does_not_block() {
        let company_id = Uuid::now_v7();
        let mut removed = soybean_harvest(company_id);
        removed.remove();
        let repository = Arc::new(FakeHarvestRepository::with(vec![
            removed,
            soybean_harvest(Uuid::now_v7()),
        ]));

        assert!(
            RegisterHarvestUseCase::new(repository)
                .handle(
                    &owner(company_id),
                    request("Soja 2025/26", "soybean", "2025-09-01", "2026-04-30")
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn rejects_a_name_already_used_in_the_company() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeHarvestRepository::with(vec![harvest(
            company_id,
            "Safra 2026",
            crate::enterprise::value_objects::crop::Crop::Corn,
            "2026-01-01",
            "2026-06-30",
        )]));

        match RegisterHarvestUseCase::new(repository)
            .handle(
                &owner(company_id),
                request("Safra 2026", "soybean", "2025-09-01", "2026-04-30"),
            )
            .await
        {
            Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "harvest_name_in_use"),
            other => panic!("expected conflict, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn rejects_an_end_before_the_start_and_an_unknown_crop() {
        let usecase = RegisterHarvestUseCase::new(Arc::new(FakeHarvestRepository::default()));
        let actor = owner(Uuid::now_v7());

        for (request, expected) in [
            (
                request("Safra", "soybean", "2026-04-30", "2025-09-01"),
                "ends_on",
            ),
            (request("Safra", "soja", "2025-09-01", "2026-04-30"), "crop"),
            (request("  ", "soybean", "2025-09-01", "2026-04-30"), "name"),
        ] {
            match usecase.handle(&actor, request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, expected)
                }
                other => panic!("expected invalid {expected}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn requires_harvest_create() {
        assert!(matches!(
            RegisterHarvestUseCase::new(Arc::new(FakeHarvestRepository::default()))
                .handle(
                    &member(Uuid::now_v7(), &["harvest:read"]),
                    request("Safra", "soybean", "2025-09-01", "2026-04-30")
                )
                .await,
            Err(UseCaseError::Forbidden("harvest:create"))
        ));
    }
}
