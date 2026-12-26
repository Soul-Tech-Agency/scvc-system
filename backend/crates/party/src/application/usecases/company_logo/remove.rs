use std::sync::{Arc, OnceLock};

use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, CONTENTION, RepositoryError, UseCaseError};
use tracing::Instrument;
use uuid::Uuid;

use super::{delete_files, logo_json, require_change};
use crate::application::repositories::traits::company_logo_repository::CompanyLogoRepository;

pub struct RemoveCompanyLogoRequest;

#[derive(Clone)]
pub struct RemoveCompanyLogoUseCase {
    logos: Arc<dyn CompanyLogoRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveCompanyLogoUseCase {
    pub fn new(logos: Arc<dyn CompanyLogoRepository>, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            logos,
            file_storage,
        }
    }

    /// The row and then the files, in a task of its own: a request dropped midway still ends.
    pub async fn handle(
        &self,
        actor: &Actor,
        _request: RemoveCompanyLogoRequest,
    ) -> Result<(), UseCaseError> {
        require_change(actor)?;
        let usecase = self.clone();
        let company_id = actor.company_id();
        let action =
            ActionPerformed::new(actor, "party.company.remove_logo", "company", company_id);
        let removing = async move { usecase.remove(company_id, &action).await };
        tokio::spawn(removing.in_current_span())
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?
    }

    async fn remove(&self, company_id: Uuid, action: &ActionPerformed) -> Result<(), UseCaseError> {
        let found = OnceLock::new();
        let removed = self
            .logos
            .remove(company_id, &|before| match before {
                Some(logo) => {
                    found.get_or_init(|| logo.clone());
                    action.clone().before(logo_json(logo))
                }
                None => action.clone(),
            })
            .await;
        let removed = match (removed, found.into_inner()) {
            (Ok(removed), _) => removed.ok_or(UseCaseError::NotFound("company_logo"))?,
            (Err(error), Some(logo)) if !is_contention(&error) => {
                match self.logos.is_saved(company_id, logo.file_id).await {
                    Ok(false) => logo,
                    Ok(true) | Err(_) => return Err(error.into()),
                }
            }
            (Err(error), _) => return Err(error.into()),
        };
        delete_files(self.file_storage.as_ref(), &removed).await;
        Ok(())
    }
}

fn is_contention(error: &RepositoryError) -> bool {
    matches!(error, RepositoryError::Conflict(what) if what == CONTENTION)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::storage::InMemoryFileStorage;

    use super::super::testing::*;
    use super::*;
    use crate::application::repositories::fakes::company_logo_repository::{
        FakeCompanyLogoRepository, LogoFailure,
    };
    use crate::application::usecases::fixtures::{company_logo, company_owned_by};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::company_logo::CompanyLogo;

    struct Harness {
        company: Company,
        logo: CompanyLogo,
        other: CompanyLogo,
        logos: Arc<FakeCompanyLogoRepository>,
        storage: Arc<InMemoryFileStorage>,
        usecase: RemoveCompanyLogoUseCase,
    }

    fn harness() -> Harness {
        let company = company_owned_by(Uuid::now_v7());
        let logo = company_logo(company.id(), 1);
        let other = company_logo(Uuid::now_v7(), 1);
        let storage = Arc::new(InMemoryFileStorage::default());
        for key in logo.keys().iter().chain(&other.keys()) {
            storage.insert(key, b"logo");
        }
        let logos = Arc::new(FakeCompanyLogoRepository::with(vec![
            logo.clone(),
            other.clone(),
        ]));
        Harness {
            usecase: RemoveCompanyLogoUseCase::new(logos.clone(), storage.clone()),
            company,
            logo,
            other,
            logos,
            storage,
        }
    }

    #[tokio::test]
    async fn removes_the_row_and_both_files_and_only_of_its_company() {
        let harness = harness();

        harness
            .usecase
            .handle(&editor(&harness.company), RemoveCompanyLogoRequest)
            .await
            .unwrap();

        assert_eq!(
            *harness.logos.logos.lock().unwrap(),
            std::slice::from_ref(&harness.other)
        );
        assert_eq!(harness.storage.keys(), harness.other.keys());
        let actions = harness.logos.actions.lock().unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "party.company.remove_logo");
        assert_eq!(actions[0].entity, "company");
        assert_eq!(actions[0].entity_id, harness.company.id());
        assert_eq!(
            actions[0].before,
            Some(json!({
                "sha256": "01".repeat(32),
                "media_type": "image/png",
                "width_px": 300,
                "height_px": 100,
            }))
        );
        assert_eq!(actions[0].after, None);
    }

    #[tokio::test]
    async fn removing_again_after_a_lost_answer_is_not_found_and_records_nothing() {
        let harness = harness();
        let owner = owner(&harness.company);
        harness
            .usecase
            .handle(&owner, RemoveCompanyLogoRequest)
            .await
            .unwrap();

        assert!(matches!(
            harness
                .usecase
                .handle(&owner, RemoveCompanyLogoRequest)
                .await,
            Err(UseCaseError::NotFound("company_logo"))
        ));
        assert_eq!(harness.logos.actions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn only_whoever_changes_the_company_removes() {
        let harness = harness();

        for refused in [
            member(&harness.company),
            assistant(&harness.company),
            key(&harness.company),
        ] {
            assert!(is_forbidden(
                harness
                    .usecase
                    .handle(&refused, RemoveCompanyLogoRequest)
                    .await
            ));
        }
        assert_eq!(harness.storage.keys().len(), 4);
        assert_eq!(harness.logos.logos.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_removal_not_recorded_deletes_no_file() {
        for failure in [
            LogoFailure::BeforeTheCommit,
            LogoFailure::Contention,
            LogoFailure::Unknown,
        ] {
            let harness = harness();
            *harness.logos.failure.lock().unwrap() = Some(failure);

            assert!(
                harness
                    .usecase
                    .handle(&owner(&harness.company), RemoveCompanyLogoRequest)
                    .await
                    .is_err()
            );
            assert_eq!(harness.storage.keys().len(), 4, "{failure:?}");
        }
    }

    #[tokio::test]
    async fn a_removal_whose_answer_was_lost_deletes_the_files_and_succeeds() {
        let harness = harness();
        *harness.logos.failure.lock().unwrap() = Some(LogoFailure::AfterTheCommit);

        harness
            .usecase
            .handle(&owner(&harness.company), RemoveCompanyLogoRequest)
            .await
            .unwrap();

        assert_eq!(harness.storage.keys(), harness.other.keys());
        assert_eq!(harness.logos.actions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_deleted_does_not_undo_the_removal() {
        let harness = harness();
        harness.storage.fail_deletes_of(&harness.logo.key(), true);

        harness
            .usecase
            .handle(&owner(&harness.company), RemoveCompanyLogoRequest)
            .await
            .unwrap();

        assert_eq!(harness.logos.logos.lock().unwrap().len(), 1);
        assert!(harness.storage.object(&harness.logo.key()).is_some());
        assert_eq!(harness.storage.keys().len(), 3);
    }
}
