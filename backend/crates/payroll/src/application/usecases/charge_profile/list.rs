use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::usecases::{PAYROLL_READ, PAYROLL_SUMMARY_READ, require_any};
use crate::enterprise::entities::charge_profile::{ChargeProfile, in_effect, valid_to};
use crate::enterprise::value_objects::competence::Competence;

pub struct ListChargeProfilesRequest {
    pub competence: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeProfileView {
    pub profile: ChargeProfile,
    pub valid_to: Option<NaiveDate>,
}

pub struct ListChargeProfilesResponse {
    pub data: Vec<ChargeProfileView>,
}

pub struct ListChargeProfilesUseCase {
    charge_profile_repository: Arc<dyn ChargeProfileRepository>,
}

impl ListChargeProfilesUseCase {
    pub fn new(charge_profile_repository: Arc<dyn ChargeProfileRepository>) -> Self {
        Self {
            charge_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListChargeProfilesRequest,
    ) -> Result<ListChargeProfilesResponse, UseCaseError> {
        require_any(actor, &[PAYROLL_SUMMARY_READ, PAYROLL_READ])?;

        let profiles = self
            .charge_profile_repository
            .list(actor.company_id())
            .await?;
        let view = |profile: &ChargeProfile| ChargeProfileView {
            profile: profile.clone(),
            valid_to: valid_to(&profiles, profile),
        };
        let data = match request.competence {
            Some(competence) => {
                let competence = Competence::new("competence", competence)?;
                in_effect(&profiles, competence)
                    .map(view)
                    .into_iter()
                    .collect()
            }
            None => profiles.iter().map(view).collect(),
        };
        Ok(ListChargeProfilesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, forbidden, member};
    use crate::enterprise::entities::charge_profile::ChargeRates;

    fn month(year: i32, month: u32) -> Competence {
        Competence::of(year, month).unwrap()
    }

    fn world() -> (World, ChargeProfile, ChargeProfile) {
        let world = World::farm();
        let january = ChargeProfile::new(
            world.company_id,
            month(2026, 1),
            ChargeRates::farm_default(),
            uuid::Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        let november = ChargeProfile::new(
            world.company_id,
            month(2026, 11),
            ChargeRates::farm_default(),
            uuid::Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        world.store.put_profile(january.clone());
        world.store.put_profile(november.clone());
        (world, january, november)
    }

    #[tokio::test]
    async fn lists_every_version_with_its_derived_end() {
        let (world, january, november) = world();

        let response = ListChargeProfilesUseCase::new(world.store.clone())
            .handle(
                &member(world.company_id, &["payroll_summary:read"]),
                ListChargeProfilesRequest { competence: None },
            )
            .await
            .unwrap();

        assert_eq!(
            response.data,
            [
                ChargeProfileView {
                    profile: january,
                    valid_to: Some("2026-10-31".parse().unwrap())
                },
                ChargeProfileView {
                    profile: november,
                    valid_to: None
                }
            ]
        );
    }

    #[tokio::test]
    async fn the_competence_filter_returns_the_version_in_effect() {
        let (world, january, _) = world();

        let response = ListChargeProfilesUseCase::new(world.store.clone())
            .handle(
                &member(world.company_id, &["payroll:read"]),
                ListChargeProfilesRequest {
                    competence: Some("2026-10-01".parse().unwrap()),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].profile, january);
    }

    #[tokio::test]
    async fn needs_the_summary_or_the_folha_permission() {
        let (world, _, _) = world();

        assert_eq!(
            forbidden(
                ListChargeProfilesUseCase::new(world.store.clone())
                    .handle(
                        &member(world.company_id, &["employee:read"]),
                        ListChargeProfilesRequest { competence: None },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll_summary:read"
        );
    }
}
