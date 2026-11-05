use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::{ChargeRatesInput, PERSONAL_FIELDS, profile_json};
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::usecases::{PAYROLL_UPDATE, actor_id, require_write};
use crate::enterprise::entities::charge_profile::ChargeProfile;

pub struct SupersedeChargeProfileRequest {
    pub id: Uuid,
    pub rates: ChargeRatesInput,
}

pub struct SupersedeChargeProfileResponse {
    pub data: ChargeProfile,
}

pub struct SupersedeChargeProfileUseCase {
    charge_profile_repository: Arc<dyn ChargeProfileRepository>,
}

impl SupersedeChargeProfileUseCase {
    pub fn new(charge_profile_repository: Arc<dyn ChargeProfileRepository>) -> Self {
        Self {
            charge_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SupersedeChargeProfileRequest,
    ) -> Result<SupersedeChargeProfileResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;

        let mut old = self
            .charge_profile_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("charge_profile"))?;
        let before = profile_json(&old);
        let replacement = old.supersede(request.rates.parse()?, actor_id(actor), now())?;

        let action = ActionPerformed::new(
            actor,
            "payroll.charge_profile.supersede",
            "charge_profile",
            replacement.id(),
        )
        .before(before)
        .after(profile_json(&replacement))
        .personal_fields(PERSONAL_FIELDS);
        self.charge_profile_repository
            .supersede(&old, &replacement, &action)
            .await?;
        Ok(SupersedeChargeProfileResponse { data: replacement })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, folha, rule_code};
    use crate::enterprise::entities::charge_profile::ChargeRates;
    use crate::enterprise::value_objects::competence::Competence;

    fn seeded() -> (World, ChargeProfile) {
        let world = World::farm();
        let profile = ChargeProfile::new(
            world.company_id,
            Competence::of(2026, 10).unwrap(),
            ChargeRates::farm_default(),
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        world.store.put_profile(profile.clone());
        (world, profile)
    }

    #[tokio::test]
    async fn an_unconfirmed_version_is_corrected_by_a_new_row_keeping_history() {
        let (world, profile) = seeded();
        let mut rates = ChargeRatesInput::farm();
        rates.fgts_rounding = "half_up".to_string();

        let response = SupersedeChargeProfileUseCase::new(world.store.clone())
            .handle(
                &folha(world.company_id),
                SupersedeChargeProfileRequest {
                    id: profile.id(),
                    rates,
                },
            )
            .await
            .unwrap();

        let stored = world.store.list(world.company_id).await.unwrap();
        assert_eq!(stored.len(), 2);
        let old = stored.iter().find(|row| row.id() == profile.id()).unwrap();
        assert_eq!(old.superseded().unwrap().by, response.data.id());
        assert_eq!(response.data.valid_from(), profile.valid_from());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "payroll.charge_profile.supersede");
        assert_eq!(action.before.as_ref().unwrap()["fgts_rounding"], "truncate");
        assert_eq!(action.after.as_ref().unwrap()["fgts_rounding"], "half_up");
    }

    #[tokio::test]
    async fn a_confirmed_version_cannot_be_corrected() {
        let (world, mut profile) = seeded();
        profile.confirm(Uuid::now_v7(), Utc::now()).unwrap();
        world.store.profiles.lock().unwrap()[0] = profile.clone();

        assert_eq!(
            rule_code(
                SupersedeChargeProfileUseCase::new(world.store.clone())
                    .handle(
                        &folha(world.company_id),
                        SupersedeChargeProfileRequest {
                            id: profile.id(),
                            rates: ChargeRatesInput::farm(),
                        },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "profile_confirmed"
        );
    }

    #[tokio::test]
    async fn another_company_s_profile_is_not_found() {
        let (world, profile) = seeded();

        assert!(matches!(
            SupersedeChargeProfileUseCase::new(world.store.clone())
                .handle(
                    &folha(Uuid::now_v7()),
                    SupersedeChargeProfileRequest {
                        id: profile.id(),
                        rates: ChargeRatesInput::farm(),
                    },
                )
                .await,
            Err(UseCaseError::NotFound("charge_profile"))
        ));
    }
}
