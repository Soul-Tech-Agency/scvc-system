use std::sync::Arc;

use shared_kernel::storage::{FileStorage, StoredFile};
use shared_kernel::{Actor, RepositoryError, UseCaseError};

use super::require_member;
use crate::application::repositories::traits::company_logo_repository::CompanyLogoRepository;
use crate::enterprise::entities::company_logo::CompanyLogo;

pub struct GetCompanyLogoRequest;

#[derive(Debug)]
pub struct GetCompanyLogoResponse {
    pub data: CompanyLogo,
    pub file: StoredFile,
}

pub struct GetCompanyLogoUseCase {
    logos: Arc<dyn CompanyLogoRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl GetCompanyLogoUseCase {
    pub fn new(logos: Arc<dyn CompanyLogoRepository>, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            logos,
            file_storage,
        }
    }

    /// A logo replaced between the row and the file is looked up again.
    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetCompanyLogoRequest,
    ) -> Result<GetCompanyLogoResponse, UseCaseError> {
        require_member(actor)?;
        let mut missing = None;
        loop {
            let logo = self
                .logos
                .find(actor.company_id())
                .await?
                .ok_or(UseCaseError::NotFound("company_logo"))?;
            if missing == Some(logo.file_id) {
                return Err(
                    RepositoryError::Unexpected("the company's logo has no file".into()).into(),
                );
            }
            if let Some(file) = self.file_storage.get(&logo.key()).await? {
                return Ok(GetCompanyLogoResponse { data: logo, file });
            }
            missing = Some(logo.file_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use shared_kernel::storage::{ByteStream, InMemoryFileStorage};
    use uuid::Uuid;

    use super::super::testing::*;
    use super::*;
    use crate::application::repositories::fakes::company_logo_repository::FakeCompanyLogoRepository;
    use crate::application::usecases::fixtures::{company_logo, company_owned_by};

    #[tokio::test]
    async fn any_member_reads_the_logo_and_a_key_or_the_assistant_does_not() {
        let company = company_owned_by(Uuid::now_v7());
        let logo = company_logo(company.id(), 1);
        let storage = Arc::new(InMemoryFileStorage::with(&logo.key(), b"logo"));
        let logos = Arc::new(FakeCompanyLogoRepository::with(vec![logo.clone()]));
        let usecase = GetCompanyLogoUseCase::new(logos, storage);

        for allowed in [owner(&company), editor(&company), member(&company)] {
            let read = usecase
                .handle(&allowed, GetCompanyLogoRequest)
                .await
                .unwrap();
            assert_eq!(read.data, logo);
            assert_eq!(read.file.size_bytes, Some(4));
        }
        for refused in [assistant(&company), key(&company)] {
            assert!(is_forbidden(
                usecase.handle(&refused, GetCompanyLogoRequest).await
            ));
        }
    }

    #[tokio::test]
    async fn no_logo_another_companys_or_a_removed_company_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let logos = Arc::new(FakeCompanyLogoRepository::with(vec![company_logo(
            Uuid::now_v7(),
            1,
        )]));
        let usecase =
            GetCompanyLogoUseCase::new(logos.clone(), Arc::new(InMemoryFileStorage::default()));
        let is_not_found = async || {
            matches!(
                usecase
                    .handle(&owner(&company), GetCompanyLogoRequest)
                    .await,
                Err(UseCaseError::NotFound("company_logo"))
            )
        };

        assert!(is_not_found().await);
        logos
            .logos
            .lock()
            .unwrap()
            .push(company_logo(company.id(), 2));
        logos.removed_companies.lock().unwrap().push(company.id());
        assert!(is_not_found().await);
    }

    #[tokio::test]
    async fn a_logo_without_its_file_is_an_error_and_not_an_empty_image() {
        let company = company_owned_by(Uuid::now_v7());
        let logos = Arc::new(FakeCompanyLogoRepository::with(vec![company_logo(
            company.id(),
            1,
        )]));
        let usecase = GetCompanyLogoUseCase::new(logos, Arc::new(InMemoryFileStorage::default()));

        assert!(matches!(
            usecase
                .handle(&owner(&company), GetCompanyLogoRequest)
                .await,
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
    }

    /// Replaces the logo when its file is asked for, as another member's sending would.
    struct ReplacedMeanwhile {
        logos: Arc<FakeCompanyLogoRepository>,
        storage: InMemoryFileStorage,
        next: CompanyLogo,
    }

    #[async_trait]
    impl FileStorage for ReplacedMeanwhile {
        async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
            self.storage.put(key, body).await
        }

        async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
            *self.logos.logos.lock().unwrap() = vec![self.next.clone()];
            self.storage.get(key).await
        }

        async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
            self.storage.delete(key).await
        }

        async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
            self.storage.delete_prefix(prefix).await
        }
    }

    #[tokio::test]
    async fn a_logo_replaced_while_it_is_read_answers_the_new_one() {
        let company = company_owned_by(Uuid::now_v7());
        let next = company_logo(company.id(), 2);
        let logos = Arc::new(FakeCompanyLogoRepository::with(vec![company_logo(
            company.id(),
            1,
        )]));
        let storage = ReplacedMeanwhile {
            logos: logos.clone(),
            storage: InMemoryFileStorage::with(&next.key(), b"new"),
            next: next.clone(),
        };

        let read = GetCompanyLogoUseCase::new(logos, Arc::new(storage))
            .handle(&owner(&company), GetCompanyLogoRequest)
            .await
            .unwrap();

        assert_eq!(read.data, next);
    }
}
