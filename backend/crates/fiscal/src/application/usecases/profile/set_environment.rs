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
        COMPANY_CNPJ, certificate, member, owner, profile, ready_profile,
    };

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

    #[tokio::test]
    async fn the_owner_moves_a_ready_profile_to_production() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![ready_profile(
            company_id,
        )]));

        let profile = usecase(profiles.clone(), company_id)
            .handle(&owner(company_id), production())
            .await
            .unwrap()
            .data;

        assert_eq!(profile.environment(), NfeEnvironment::Production);
        let action = &profiles.actions()[0];
        assert_eq!(action.action, "fiscal.profile.set_environment");
        assert_eq!(action.after.as_ref().unwrap()["environment"], "production");
    }

    #[tokio::test]
    async fn production_needs_a_valid_certificate() {
        let company_id = Uuid::now_v7();
        let mut expired = profile(company_id);
        expired.set_certificate(certificate(-1));

        for stored in [profile(company_id), expired] {
            let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![stored]));
            assert!(matches!(
                usecase(profiles.clone(), company_id)
                    .handle(&owner(company_id), production())
                    .await,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "fiscal_profile_incomplete",
                    ..
                }))
            ));
            assert!(profiles.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn a_missing_certificate_is_refused_before_an_empty_production_counter() {
        let company_id = Uuid::now_v7();
        let mut stored = profile(company_id);
        stored
            .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                next_production_number: None,
                ..stored.data()
            })
            .unwrap();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![stored]));

        assert!(matches!(
            usecase(profiles.clone(), company_id)
                .handle(&owner(company_id), production())
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "fiscal_profile_incomplete",
                ..
            }))
        ));
        assert!(profiles.actions().is_empty());
    }

    #[tokio::test]
    async fn production_is_refused_while_its_counter_is_empty() {
        let company_id = Uuid::now_v7();
        let mut stored = ready_profile(company_id);
        stored
            .change(crate::enterprise::entities::fiscal_profile::ProfileData {
                next_production_number: None,
                ..stored.data()
            })
            .unwrap();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![stored]));

        match usecase(profiles.clone(), company_id)
            .handle(&owner(company_id), production())
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "production_number_missing");
                assert_eq!(
                    message,
                    "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção."
                );
            }
            other => panic!("expected production_number_missing, got {:?}", other.err()),
        }
        assert!(profiles.actions().is_empty());
        assert_eq!(
            profiles.stored(company_id).unwrap().environment(),
            NfeEnvironment::Homologation
        );
    }

    #[tokio::test]
    async fn production_is_refused_after_a_series_change_emptied_its_counter() {
        let company_id = Uuid::now_v7();
        let profiles = Arc::new(FakeFiscalProfileRepository::with(vec![ready_profile(
            company_id,
        )]));
        profiles.change_series(company_id, 2);

        match usecase(profiles.clone(), company_id)
            .handle(&owner(company_id), production())
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "production_number_missing");
                assert_eq!(
                    message,
                    "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção."
                );
            }
            other => panic!("expected production_number_missing, got {:?}", other.err()),
        }
        assert_eq!(
            profiles.stored(company_id).unwrap().environment(),
            NfeEnvironment::Homologation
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
