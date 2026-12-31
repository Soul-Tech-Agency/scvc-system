use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, UseCaseError};

use super::company_document;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::fiscal_profile_repository::{
    CounterLocks, FiscalProfileRepository,
};
use crate::enterprise::entities::fiscal_profile::FiscalProfile;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

pub struct SetEnvironmentRequest {
    pub environment: String,
}

pub struct SetEnvironmentResponse {
    pub data: FiscalProfile,
    pub document: Document,
    pub locks: CounterLocks,
}

pub struct SetEnvironmentUseCase {
    profile_repository: Arc<dyn FiscalProfileRepository>,
    companies: Arc<dyn CompanyDirectory>,
}

impl SetEnvironmentUseCase {
    pub fn new(
        profile_repository: Arc<dyn FiscalProfileRepository>,
        companies: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            profile_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetEnvironmentRequest,
    ) -> Result<SetEnvironmentResponse, UseCaseError> {
        actor.require_owner()?;
        let environment = request.environment.parse::<NfeEnvironment>()?;

        let mut profile = self
            .profile_repository
            .find(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("fiscal_profile"))?;
        let document = company_document(self.companies.as_ref(), actor.company_id()).await?;
        let before = profile.environment();
        if before != environment {
            environment.require_open()?;
        }
        profile.set_environment(environment, Utc::now())?;
        if before == environment {
            return Ok(SetEnvironmentResponse {
                data: profile,
                document,
                locks: self
                    .profile_repository
                    .counter_locks(actor.company_id())
                    .await?,
            });
        }

        let action = ActionPerformed::new(
            actor,
            "fiscal.profile.set_environment",
            "fiscal_profile",
            actor.company_id(),
        )
        .before(json!({ "environment": before.as_str() }))
        .after(json!({ "environment": environment.as_str() }));
        self.profile_repository.save(&profile, &action).await?;

        Ok(SetEnvironmentResponse {
            data: profile,
            document,
            locks: self
                .profile_repository
                .counter_locks(actor.company_id())
                .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::fakes::fiscal_profile_repository::FakeFiscalProfileRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, member, owner, profile, ready_profile,
    };
    use crate::enterprise::value_objects::nfe_environment::PRODUCTION_CLOSED;

    fn usecase(
        profiles: Arc<FakeFiscalProfileRepository>,
        company_id: Uuid,
    ) -> SetEnvironmentUseCase {
        SetEnvironmentUseCase::new(
            profiles,
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
        )
    }

    fn production() -> SetEnvironmentRequest {
        SetEnvironmentRequest {
            environment: "production".to_string(),
        }
    }

    fn in_production(company_id: Uuid) -> FiscalProfile {
        let mut stored = ready_profile(company_id);
        stored
            .set_environment(NfeEnvironment::Production, Utc::now())
            .unwrap();
        stored
    }

    #[tokio::test]
    async fn production_is_refused_while_it_is_closed_whatever_the_profile_lacks() {
        let company_id = Uuid::now_v7();

        for stored in [ready_profile(company_id), profile(company_id)] {
            let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![stored]));
            assert!(matches!(
                usecase(profiles.clone(), company_id)
                    .handle(&owner(company_id), production())
                    .await,
                Err(UseCaseError::Domain(DomainError::Rule { code: "production_issuing_closed", message }))
                    if message == PRODUCTION_CLOSED
            ));
            assert!(profiles.actions().is_empty());
            assert_eq!(
                profiles.stored(company_id).unwrap().environment(),
                NfeEnvironment::Homologation
            );
        }
    }

    #[tokio::test]
    async fn a_profile_already_in_production_stays_there_when_asked_again() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![in_production(
            company_id,
        )]));

        let kept = usecase(profiles.clone(), company_id)
            .handle(&owner(company_id), production())
            .await
            .unwrap()
            .data;

        assert_eq!(kept.environment(), NfeEnvironment::Production);
        assert!(profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn the_owner_takes_a_profile_in_production_back_to_homologation() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![in_production(
            company_id,
        )]));

        let back = usecase(profiles.clone(), company_id)
            .handle(
                &owner(company_id),
                SetEnvironmentRequest {
                    environment: "homologation".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(back.environment(), NfeEnvironment::Homologation);
        let action = &profiles.actions()[0];
        assert_eq!(action.action, "fiscal.profile.set_environment");
        assert_eq!(action.before.as_ref().unwrap()["environment"], "production");
        assert_eq!(
            action.after.as_ref().unwrap()["environment"],
            "homologation"
        );
    }

    #[tokio::test]
    async fn refuses_an_unknown_environment_and_a_member() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![ready_profile(
            company_id,
        )]));

        assert!(matches!(
            usecase(profiles.clone(), company_id)
                .handle(
                    &owner(company_id),
                    SetEnvironmentRequest {
                        environment: "producao".to_string()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "environment",
                ..
            }))
        ));
        assert!(matches!(
            usecase(profiles, company_id)
                .handle(&member(company_id, &["invoice:update"]), production())
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
