use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError, now};

use super::{ChargeRatesInput, PERSONAL_FIELDS, profile_json};
use crate::application::repositories::traits::charge_profile_repository::{
    ChargeProfileRepository, NOT_AFTER_LATEST,
};
use crate::application::usecases::{PAYROLL_CREATE, actor_id, map_conflict, require_write};
use crate::enterprise::entities::charge_profile::{ChargeProfile, latest_live};
use crate::enterprise::value_objects::competence::Competence;

pub struct CreateChargeProfileRequest {
    pub valid_from: NaiveDate,
    pub rates: ChargeRatesInput,
}

pub struct CreateChargeProfileResponse {
    pub data: ChargeProfile,
}

pub struct CreateChargeProfileUseCase {
    charge_profile_repository: Arc<dyn ChargeProfileRepository>,
}

fn not_after_latest() -> UseCaseError {
    DomainError::Invalid {
        field: "valid_from",
        message: "A nova vigência precisa começar depois da última.".to_string(),
    }
    .into()
}

impl CreateChargeProfileUseCase {
    pub fn new(charge_profile_repository: Arc<dyn ChargeProfileRepository>) -> Self {
        Self {
            charge_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CreateChargeProfileRequest,
    ) -> Result<CreateChargeProfileResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let valid_from = Competence::new("valid_from", request.valid_from)?;
        let profile = ChargeProfile::new(
            actor.company_id(),
            valid_from,
            request.rates.parse()?,
            actor_id(actor),
            now(),
        )?;
        let existing = self
            .charge_profile_repository
            .list(actor.company_id())
            .await?;
        if latest_live(&existing).is_some_and(|latest| latest.valid_from() >= valid_from) {
            return Err(not_after_latest());
        }

        let action = ActionPerformed::new(
            actor,
            "payroll.charge_profile.create",
            "charge_profile",
            profile.id(),
        )
        .after(profile_json(&profile))
        .personal_fields(PERSONAL_FIELDS);
        self.charge_profile_repository
            .add(&profile, &action)
            .await
            .map_err(|error| map_conflict(error, NOT_AFTER_LATEST, not_after_latest))?;
        Ok(CreateChargeProfileResponse { data: profile })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, folha, forbidden, invalid_field, member};
    use crate::enterprise::entities::charge_profile::ChargeRates;

    fn request(valid_from: &str, third_party_rate: i32) -> CreateChargeProfileRequest {
        let mut rates = ChargeRatesInput::farm();
        rates.third_parties = vec![("salario_educacao".to_string(), third_party_rate)];
        CreateChargeProfileRequest {
            valid_from: valid_from.parse().unwrap(),
            rates,
        }
    }

    fn seeded() -> World {
        let world = World::farm();
        world.store.put_profile(
            ChargeProfile::new(
                world.company_id,
                Competence::of(2026, 1).unwrap(),
                ChargeRates::farm_default(),
                Uuid::nil(),
                Utc::now(),
            )
            .unwrap(),
        );
        world
    }

    #[tokio::test]
    async fn a_new_vigencia_starts_after_the_latest_and_is_audited() {
        let world = seeded();

        let response = CreateChargeProfileUseCase::new(world.store.clone())
            .handle(&folha(world.company_id), request("2026-11-01", 300))
            .await
            .unwrap();

        assert_eq!(response.data.rates().third_parties_total(), 300);
        assert!(response.data.pending_confirmation());
        assert_eq!(
            world.store.action_names(),
            ["payroll.charge_profile.create"]
        );
    }

    #[tokio::test]
    async fn refuses_a_vigencia_that_does_not_start_later_or_mid_month() {
        let world = seeded();
        let usecase = CreateChargeProfileUseCase::new(world.store.clone());

        assert_eq!(
            invalid_field(
                usecase
                    .handle(&folha(world.company_id), request("2026-01-01", 300))
                    .await
                    .map(|response| response.data)
            ),
            "valid_from"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(&folha(world.company_id), request("2026-11-15", 300))
                    .await
                    .map(|response| response.data)
            ),
            "valid_from"
        );
    }

    #[tokio::test]
    async fn needs_payroll_create_and_read() {
        let world = seeded();
        let usecase = CreateChargeProfileUseCase::new(world.store.clone());

        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["payroll:create"]),
                        request("2026-11-01", 300)
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:read"
        );
        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["payroll:read"]),
                        request("2026-11-01", 300)
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:create"
        );
    }
}
