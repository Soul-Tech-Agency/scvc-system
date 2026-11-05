use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, profile_json};
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::usecases::{PAYROLL_UPDATE, actor_id, require_write};
use crate::enterprise::entities::charge_profile::ChargeProfile;

pub struct ConfirmChargeProfileRequest {
    pub id: Uuid,
}

pub struct ConfirmChargeProfileResponse {
    pub data: ChargeProfile,
}

pub struct ConfirmChargeProfileUseCase {
    charge_profile_repository: Arc<dyn ChargeProfileRepository>,
}

impl ConfirmChargeProfileUseCase {
    pub fn new(charge_profile_repository: Arc<dyn ChargeProfileRepository>) -> Self {
        Self {
            charge_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ConfirmChargeProfileRequest,
    ) -> Result<ConfirmChargeProfileResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;

        let mut profile = self
            .charge_profile_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("charge_profile"))?;
        let before = profile_json(&profile);
        profile.confirm(actor_id(actor), now())?;

        let action = ActionPerformed::new(
            actor,
            "payroll.charge_profile.confirm",
            "charge_profile",
            profile.id(),
        )
        .before(before)
        .after(profile_json(&profile))
        .personal_fields(PERSONAL_FIELDS);
        self.charge_profile_repository
            .confirm(&profile, &action)
            .await?;
        Ok(ConfirmChargeProfileResponse { data: profile })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, folha, member, rule_code};
    use crate::enterprise::entities::charge_profile::ChargeRates;
    use crate::enterprise::value_objects::competence::Competence;

    #[tokio::test]
    async fn confirming_with_the_accountant_clears_the_pending_flag_once() {
        let world = World::farm();
        let profile = ChargeProfile::new(
            world.company_id,
            Competence::of(2026, 1).unwrap(),
            ChargeRates::farm_default(),
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();
        world.store.put_profile(profile.clone());
        let usecase = ConfirmChargeProfileUseCase::new(world.store.clone());

        let response = usecase
            .handle(
                &folha(world.company_id),
                ConfirmChargeProfileRequest { id: profile.id() },
            )
            .await
            .unwrap();

        assert!(!response.data.pending_confirmation());
        assert_eq!(
            rule_code(
                usecase
                    .handle(
                        &folha(world.company_id),
                        ConfirmChargeProfileRequest { id: profile.id() },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "profile_confirmed"
        );
        assert!(
            usecase
                .handle(
                    &member(world.company_id, &["payroll:read"]),
                    ConfirmChargeProfileRequest { id: profile.id() },
                )
                .await
                .is_err()
        );
        assert_eq!(
            world.store.action_names(),
            ["payroll.charge_profile.confirm"]
        );
    }
}
