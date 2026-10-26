use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, check_overlap, harvest_json};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::value_objects::harvest_season::HarvestSeason;

pub struct UpdateHarvestRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    pub season: Option<Option<String>>,
}

pub struct UpdateHarvestResponse {
    pub data: Harvest,
}

pub struct UpdateHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl UpdateHarvestUseCase {
    pub fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub async fn handle(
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
        let before = harvest_json(&harvest);
        let previous = harvest.clone();

        if let Some(name) = &request.name {
            harvest.rename(name)?;
        }
        harvest.change_period(
            request.starts_on.unwrap_or(harvest.starts_on()),
            request.ends_on.unwrap_or(harvest.ends_on()),
        )?;

        if let Some(season) = &request.season {
            harvest.change_season(
                season
                    .as_deref()
                    .map(str::parse::<HarvestSeason>)
                    .transpose()?,
            );
        }

        let after = harvest_json(&harvest);
        if before == after {
            return Ok(UpdateHarvestResponse { data: harvest });
        }
        if harvest.name() != previous.name()
            && self
                .harvest_repository
                .name_taken(actor.company_id(), harvest.name(), Some(harvest.id()))
                .await?
        {
            return Err(conflict("harvest_name_in_use", NAME_IN_USE));
        }
        if (harvest.starts_on(), harvest.ends_on(), harvest.season())
            != (previous.starts_on(), previous.ends_on(), previous.season())
        {
            check_overlap(self.harvest_repository.as_ref(), &harvest).await?;
        }

        let action =
            ActionPerformed::new(actor, "inventory.harvest.update", "harvest", harvest.id())
                .before(before)
                .after(after);
        self.harvest_repository.save(&harvest, &action).await?;

        Ok(UpdateHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::usecases::fixtures::{date, harvest, member, soybean_harvest};
    use crate::enterprise::value_objects::crop::Crop;

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["harvest:update"])
    }

    fn request(id: Uuid) -> UpdateHarvestRequest {
        UpdateHarvestRequest {
            id,
            name: None,
            starts_on: None,
            ends_on: None,
            season: None,
        }
    }

    #[tokio::test]
    async fn changes_the_name_and_the_dates_but_never_the_crop() {
        let company_id = Uuid::now_v7();
        let stored = soybean_harvest(company_id);
        let repository = Arc::new(FakeHarvestRepository::with(vec![stored.clone()]));

        let updated = UpdateHarvestUseCase::new(repository.clone())
            .handle(
                &actor(company_id),
                UpdateHarvestRequest {
                    name: Some("Soja 25/26".to_string()),
                    ends_on: Some(date("2026-05-31")),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Soja 25/26");
        assert_eq!(updated.starts_on(), stored.starts_on());
        assert_eq!(updated.ends_on(), date("2026-05-31"));
        assert_eq!(updated.crop(), Crop::Soybean);
        let action = &repository.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["ends_on"], "2026-04-30");
        assert_eq!(action.after.as_ref().unwrap()["ends_on"], "2026-05-31");
    }

    #[tokio::test]
    async fn rejects_new_dates_that_overlap_another_harvest_of_the_crop() {
        let company_id = Uuid::now_v7();
        let stored = soybean_harvest(company_id);
        let next = harvest(
            company_id,
            "Soja 2026/27",
            Crop::Soybean,
            "2026-09-01",
            "2027-04-30",
        );
        let repository = Arc::new(FakeHarvestRepository::with(vec![stored.clone(), next]));

        assert!(matches!(
            UpdateHarvestUseCase::new(repository.clone())
                .handle(
                    &actor(company_id),
                    UpdateHarvestRequest {
                        ends_on: Some(date("2026-09-01")),
                        ..request(stored.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "harvest_overlap",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn sets_and_clears_the_type_and_a_new_type_meets_the_overlap_rule() {
        let company_id = Uuid::now_v7();
        let summer = harvest(
            company_id,
            "Milho verão 2025/26",
            Crop::Corn,
            "2025-09-01",
            "2026-07-31",
        );
        let mut second = harvest(
            company_id,
            "Milho safrinha 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-08-31",
        );
        second.change_season(Some(HarvestSeason::Second));
        let repository = Arc::new(FakeHarvestRepository::with(vec![
            summer.clone(),
            second.clone(),
        ]));
        let usecase = UpdateHarvestUseCase::new(repository.clone());

        let typed = usecase
            .handle(
                &actor(company_id),
                UpdateHarvestRequest {
                    season: Some(Some("first".to_string())),
                    ..request(summer.id())
                },
            )
            .await
            .unwrap()
            .data;
        let same_type = usecase
            .handle(
                &actor(company_id),
                UpdateHarvestRequest {
                    season: Some(Some("first".to_string())),
                    ..request(second.id())
                },
            )
            .await;
        let cleared = usecase
            .handle(
                &actor(company_id),
                UpdateHarvestRequest {
                    season: Some(None),
                    ..request(second.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(typed.season(), Some(HarvestSeason::First));
        assert!(matches!(
            same_type,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "harvest_overlap",
                ..
            }))
        ));
        assert_eq!(cleared.season(), None);
        let actions = repository.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[1].before.as_ref().unwrap()["season"], "second");
        assert!(actions[1].after.as_ref().unwrap()["season"].is_null());
    }

    #[tokio::test]
    async fn rejects_an_end_before_the_start() {
        let company_id = Uuid::now_v7();
        let stored = soybean_harvest(company_id);

        assert!(matches!(
            UpdateHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![stored.clone()])))
                .handle(
                    &actor(company_id),
                    UpdateHarvestRequest {
                        ends_on: Some(date("2025-01-01")),
                        ..request(stored.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "ends_on",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_the_name_of_another_harvest() {
        let company_id = Uuid::now_v7();
        let stored = soybean_harvest(company_id);
        let other = harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        let repository = Arc::new(FakeHarvestRepository::with(vec![stored.clone(), other]));

        assert!(matches!(
            UpdateHarvestUseCase::new(repository)
                .handle(
                    &actor(company_id),
                    UpdateHarvestRequest {
                        name: Some("Milho 2026".to_string()),
                        ..request(stored.id())
                    },
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "harvest_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing() {
        let company_id = Uuid::now_v7();
        let stored = soybean_harvest(company_id);
        let repository = Arc::new(FakeHarvestRepository::with(vec![stored.clone()]));

        UpdateHarvestUseCase::new(repository.clone())
            .handle(
                &actor(company_id),
                UpdateHarvestRequest {
                    starts_on: Some(stored.starts_on()),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_harvest_update() {
        let company_id = Uuid::now_v7();
        let stored = soybean_harvest(company_id);

        assert!(matches!(
            UpdateHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![stored.clone()])))
                .handle(&member(company_id, &["harvest:read"]), request(stored.id()))
                .await,
            Err(UseCaseError::Forbidden("harvest:update"))
        ));
    }

    #[tokio::test]
    async fn a_harvest_of_another_company_is_not_found() {
        let stored = soybean_harvest(Uuid::now_v7());

        assert!(matches!(
            UpdateHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![stored.clone()])))
                .handle(&actor(Uuid::now_v7()), request(stored.id()))
                .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
    }
}
