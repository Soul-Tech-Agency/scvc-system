use std::sync::Arc;

use bytes::Bytes;
use chrono::{SubsecRound, Utc};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::print_image::{ImagePurpose, PrintImage, busy, print_image};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, CONTENTION, RepositoryError, UseCaseError};
use tracing::Instrument;
use uuid::Uuid;

use super::{delete_files, logo_json, require_change};
use crate::application::repositories::traits::company_logo_repository::{
    CompanyLogoRepository, LogoSet,
};
use crate::enterprise::entities::company_logo::CompanyLogo;

pub struct SetCompanyLogoRequest {
    pub file: Bytes,
}

#[derive(Debug)]
pub struct SetCompanyLogoResponse {
    pub data: CompanyLogo,
}

#[derive(Clone)]
pub struct SetCompanyLogoUseCase {
    logos: Arc<dyn CompanyLogoRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl SetCompanyLogoUseCase {
    pub fn new(logos: Arc<dyn CompanyLogoRepository>, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            logos,
            file_storage,
        }
    }

    /// What is checked before the body is read.
    pub fn check(&self, actor: &Actor) -> Result<(), UseCaseError> {
        require_change(actor).map(drop)
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetCompanyLogoRequest,
    ) -> Result<SetCompanyLogoResponse, UseCaseError> {
        let updated_by = require_change(actor)?;
        let files = print_image(request.file, ImagePurpose::Logo).await?;
        let print = files.print();
        let logo = CompanyLogo {
            company_id: actor.company_id(),
            file_id: Uuid::now_v7(),
            format: files.format(),
            width_px: print.width(),
            height_px: print.height(),
            size_bytes: print.bytes().len(),
            sha256: Sha256::digest(print.bytes()).to_vec(),
            updated_by,
            updated_at: Utc::now().trunc_subsecs(6),
        };
        let action = ActionPerformed::new(
            actor,
            "party.company.update_logo",
            "company",
            logo.company_id,
        )
        .after(logo_json(&logo));
        let usecase = self.clone();
        let saving = async move { usecase.save(logo, &files, &action).await };
        tokio::spawn(saving.in_current_span())
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?
            .map(|data| SetCompanyLogoResponse { data })
    }

    /// Runs in a task of its own: a request dropped midway still ends in the new logo recorded and
    /// the old one's files deleted, or in the old one untouched.
    async fn save(
        &self,
        logo: CompanyLogo,
        files: &PrintImage,
        action: &ActionPerformed,
    ) -> Result<CompanyLogo, UseCaseError> {
        if !self.logos.company_is_active(logo.company_id).await? {
            return Err(UseCaseError::NotFound("company"));
        }
        if let Err(error) = self.store(&logo, files).await {
            self.delete(&logo).await;
            return Err(error);
        }
        let set = self
            .logos
            .set(&logo, &|before| match before {
                Some(before) => action.clone().before(logo_json(before)),
                None => action.clone(),
            })
            .await;
        let refusal = match set {
            Ok(LogoSet::Saved(replaced)) => {
                if let Some(replaced) = replaced {
                    self.delete(&replaced).await;
                }
                return Ok(logo);
            }
            Ok(LogoSet::Same(same)) => {
                self.delete(&logo).await;
                return Ok(same);
            }
            Ok(LogoSet::NoCompany) => UseCaseError::NotFound("company"),
            Err(RepositoryError::Conflict(what)) if what == CONTENTION => busy(),
            Err(error) => match self.logos.is_saved(logo.company_id, logo.file_id).await {
                Ok(true) => {
                    tracing::warn!(
                        company_id = %logo.company_id,
                        "the company's logo was saved but the files of the one before it may be kept"
                    );
                    return Ok(logo);
                }
                Ok(false) => error.into(),
                Err(_) => {
                    tracing::warn!(
                        company_id = %logo.company_id,
                        file_id = %logo.file_id,
                        "could not tell whether the company's logo was saved; its files are kept"
                    );
                    return Err(error.into());
                }
            },
        };
        self.delete(&logo).await;
        Err(refusal)
    }

    async fn store(&self, logo: &CompanyLogo, files: &PrintImage) -> Result<(), UseCaseError> {
        for (key, file) in logo.keys().iter().zip([files.print(), files.preview()]) {
            let bytes = file.bytes().clone();
            let body = futures_util::stream::once(async move { Ok(bytes) }).boxed();
            self.file_storage.put(key, body).await?;
        }
        Ok(())
    }

    async fn delete(&self, logo: &CompanyLogo) {
        delete_files(self.file_storage.as_ref(), logo).await;
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::print_image::PrintFormat;
    use shared_kernel::storage::InMemoryFileStorage;

    use super::super::testing::*;
    use super::*;
    use crate::application::repositories::fakes::company_logo_repository::{
        FakeCompanyLogoRepository, LogoFailure,
    };
    use crate::application::usecases::fixtures::{LOGO_FILE, company_logo, company_owned_by};
    use crate::enterprise::entities::company::Company;

    struct Harness {
        company: Company,
        logos: Arc<FakeCompanyLogoRepository>,
        storage: Arc<InMemoryFileStorage>,
        usecase: SetCompanyLogoUseCase,
    }

    impl Harness {
        fn new() -> Self {
            let logos = Arc::new(FakeCompanyLogoRepository::default());
            let storage = Arc::new(InMemoryFileStorage::default());
            Self {
                company: company_owned_by(Uuid::now_v7()),
                usecase: SetCompanyLogoUseCase::new(logos.clone(), storage.clone()),
                logos,
                storage,
            }
        }

        /// The company's present logo, with its two files.
        fn with_a_logo() -> (Self, CompanyLogo) {
            let harness = Self::new();
            let old = company_logo(harness.company.id(), 1);
            for key in old.keys() {
                harness.storage.insert(&key, b"old");
            }
            harness.logos.logos.lock().unwrap().push(old.clone());
            (harness, old)
        }

        async fn send(&self, actor: &Actor) -> Result<CompanyLogo, UseCaseError> {
            let file = Bytes::from_static(LOGO_FILE);
            self.usecase
                .handle(actor, SetCompanyLogoRequest { file })
                .await
                .map(|response| response.data)
        }

        fn logo(&self) -> Option<CompanyLogo> {
            self.logos.logos.lock().unwrap().first().cloned()
        }
    }

    #[tokio::test]
    async fn keeps_the_two_files_written_here_and_never_the_one_sent() {
        let harness = Harness::new();
        let owner = owner(&harness.company);

        let logo = harness.send(&owner).await.unwrap();

        assert_eq!(logo.company_id, harness.company.id());
        assert_eq!(Some(logo.updated_by), owner.caller().user_id());
        assert_eq!(logo.format, PrintFormat::Jpeg);
        assert!(logo.width_px.max(logo.height_px) <= 600);
        assert_eq!(harness.logo(), Some(logo.clone()));
        assert_eq!(harness.storage.keys(), logo.keys());
        assert_eq!(
            logo.key(),
            format!("party/{}/{}", harness.company.id(), logo.file_id)
        );
        let stored = harness.storage.object(&logo.key()).unwrap();
        assert_ne!(stored, LOGO_FILE);
        assert_eq!(stored.len(), logo.size_bytes);
        assert_eq!(Sha256::digest(&stored).to_vec(), logo.sha256);
    }

    #[tokio::test]
    async fn replacing_records_the_new_one_and_then_deletes_the_old_files() {
        let (harness, old) = Harness::with_a_logo();

        let new = harness.send(&editor(&harness.company)).await.unwrap();

        assert_eq!(harness.logo(), Some(new.clone()));
        assert_eq!(harness.storage.keys(), new.keys());
        assert_eq!(harness.storage.deleted(), old.keys());
        let actions = harness.logos.actions.lock().unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "party.company.update_logo");
        assert_eq!(actions[0].entity, "company");
        assert_eq!(actions[0].entity_id, harness.company.id());
        assert_eq!(actions[0].before, Some(logo_json(&old)));
        assert_eq!(actions[0].after, Some(logo_json(&new)));
    }

    #[tokio::test]
    async fn only_an_owner_or_whoever_has_company_update_sends() {
        let harness = Harness::new();
        for refused in [
            member(&harness.company),
            assistant(&harness.company),
            key(&harness.company),
        ] {
            assert!(is_forbidden(harness.usecase.check(&refused)));
            assert!(is_forbidden(harness.send(&refused).await));
        }
        assert!(harness.storage.keys().is_empty());

        for allowed in [owner(&harness.company), editor(&harness.company)] {
            assert!(harness.usecase.check(&allowed).is_ok());
            assert!(harness.send(&allowed).await.is_ok());
        }
    }

    #[tokio::test]
    async fn the_same_logo_sent_again_after_a_lost_answer_changes_nothing() {
        let harness = Harness::new();
        let owner = owner(&harness.company);
        let first = harness.send(&owner).await.unwrap();

        let again = harness.send(&owner).await.unwrap();

        assert_eq!(again, first);
        assert_eq!(harness.storage.keys(), first.keys());
        assert_eq!(harness.logos.actions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_file_that_is_not_an_image_keeps_the_present_logo() {
        let (harness, old) = Harness::with_a_logo();
        let file = Bytes::from_static(b"%PDF-1.7\n");

        let refused = harness
            .usecase
            .handle(&owner(&harness.company), SetCompanyLogoRequest { file })
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "file",
                ..
            }))
        ));
        assert_eq!(harness.logo(), Some(old.clone()));
        assert_eq!(harness.storage.keys(), old.keys());
    }

    #[tokio::test]
    async fn a_failed_storage_keeps_the_present_logo() {
        let (harness, old) = Harness::with_a_logo();
        harness.storage.fail_puts(true);

        assert!(harness.send(&owner(&harness.company)).await.is_err());

        assert_eq!(harness.logo(), Some(old.clone()));
        assert_eq!(harness.storage.keys(), old.keys());
        assert!(harness.logos.actions.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_logo_not_recorded_leaves_no_file_and_keeps_the_present_one() {
        for failure in [LogoFailure::BeforeTheCommit, LogoFailure::Contention] {
            let (harness, old) = Harness::with_a_logo();
            *harness.logos.failure.lock().unwrap() = Some(failure);

            let refused = harness.send(&owner(&harness.company)).await.unwrap_err();

            let is_busy = matches!(&refused, UseCaseError::Detailed(detailed)
                if detailed.code == "busy");
            assert_eq!(is_busy, failure == LogoFailure::Contention);
            assert_eq!(harness.logo(), Some(old.clone()));
            assert_eq!(harness.storage.keys(), old.keys(), "{failure:?}");
        }
    }

    #[tokio::test]
    async fn a_commit_whose_answer_was_lost_keeps_the_new_logo() {
        let (harness, _) = Harness::with_a_logo();
        *harness.logos.failure.lock().unwrap() = Some(LogoFailure::AfterTheCommit);

        let new = harness.send(&owner(&harness.company)).await.unwrap();

        assert_eq!(harness.logo(), Some(new.clone()));
        for key in new.keys() {
            assert!(harness.storage.object(&key).is_some());
        }
    }

    #[tokio::test]
    async fn every_file_stays_when_nobody_can_tell_whether_the_logo_was_recorded() {
        let (harness, _) = Harness::with_a_logo();
        *harness.logos.failure.lock().unwrap() = Some(LogoFailure::Unknown);

        assert!(harness.send(&owner(&harness.company)).await.is_err());

        assert_eq!(harness.storage.keys().len(), 4);
    }

    #[tokio::test]
    async fn an_old_file_that_cannot_be_deleted_does_not_undo_the_new_logo() {
        let (harness, old) = Harness::with_a_logo();
        harness.storage.fail_deletes(true);

        let new = harness.send(&owner(&harness.company)).await.unwrap();

        assert_eq!(harness.logo(), Some(new));
        assert!(harness.storage.object(&old.key()).is_some());
    }

    #[tokio::test]
    async fn a_company_removed_meanwhile_stores_nothing() {
        let harness = Harness::new();
        harness
            .logos
            .removed_companies
            .lock()
            .unwrap()
            .push(harness.company.id());

        assert!(matches!(
            harness.send(&owner(&harness.company)).await,
            Err(UseCaseError::NotFound("company"))
        ));
        assert!(harness.storage.keys().is_empty());
        assert!(harness.storage.deleted().is_empty());
    }
}
