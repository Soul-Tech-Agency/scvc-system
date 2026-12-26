use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::ports::pdf_store::{PdfStore, company_folder};
use crate::application::repositories::issued_form_repository::{
    IssuedFormRepository, PurgedCounts,
};

pub struct PurgeCompanyDataRequest {
    pub inbox: InboxEntry,
}

#[derive(Debug)]
pub struct PurgeCompanyDataResponse {
    pub data: Option<PurgedCounts>,
}

pub struct PurgeCompanyDataUseCase {
    issued_forms: Arc<dyn IssuedFormRepository>,
    pdfs: Arc<dyn PdfStore>,
}

impl PurgeCompanyDataUseCase {
    pub fn new(issued_forms: Arc<dyn IssuedFormRepository>, pdfs: Arc<dyn PdfStore>) -> Self {
        Self { issued_forms, pdfs }
    }

    /// Files go before the rows, and once more after them: a sending under way may have stored its
    /// files in between.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyDataRequest,
    ) -> Result<PurgeCompanyDataResponse, UseCaseError> {
        let company_id = actor.company_id();
        let files = self.pdfs.delete_prefix(&company_folder(company_id)).await?;
        let action = ActionPerformed::new(
            actor,
            "printable_forms.company_purged",
            "company",
            company_id,
        )
        .after(json!({ "files": files }));
        let counts = self
            .issued_forms
            .purge_company(company_id, &request.inbox, &action)
            .await?;
        self.pdfs.delete_prefix(&company_folder(company_id)).await?;
        Ok(PurgeCompanyDataResponse { data: counts })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::pdf_store::FakePdfStore;
    use crate::application::ports::pdf_store::{StoredPdf, pdf_key};
    use crate::application::repositories::fakes::issued_form_repository::FakeIssuedFormRepository;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::template::testing::{company, other_company};

    fn entry(event_id: Uuid) -> InboxEntry {
        InboxEntry {
            event_id,
            subscriber: "printable_forms.CompanyPurged",
        }
    }

    #[tokio::test]
    async fn deletes_the_company_pdfs_and_records_the_event_once() {
        let issued = Arc::new(FakeIssuedFormRepository::new(Arc::new(
            FakeTemplateRepository::default(),
        )));
        let pdfs = Arc::new(FakePdfStore::default());
        pdfs.put(&pdf_key(company(), Uuid::from_u128(1)), b"a".to_vec())
            .await
            .unwrap();
        pdfs.put(&pdf_key(other_company(), Uuid::from_u128(2)), b"b".to_vec())
            .await
            .unwrap();
        let usecase = PurgeCompanyDataUseCase::new(issued.clone(), pdfs.clone());
        let actor = Actor::system(None, company());
        let event = Uuid::now_v7();
        let first = usecase
            .handle(
                &actor,
                PurgeCompanyDataRequest {
                    inbox: entry(event),
                },
            )
            .await
            .unwrap();
        assert!(first.data.is_some());
        assert_eq!(pdfs.keys(), [pdf_key(other_company(), Uuid::from_u128(2))]);
        let again = usecase
            .handle(
                &actor,
                PurgeCompanyDataRequest {
                    inbox: entry(event),
                },
            )
            .await
            .unwrap();
        assert!(again.data.is_none());
        assert_eq!(issued.actions().len(), 1);
    }

    struct LateFile {
        pdfs: FakePdfStore,
        key: Mutex<Option<String>>,
    }

    #[async_trait]
    impl PdfStore for LateFile {
        async fn put(&self, key: &str, pdf: Vec<u8>) -> Result<StoredPdf, UseCaseError> {
            self.pdfs.put(key, pdf).await
        }

        async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
            self.pdfs.get(key).await
        }

        async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
            let deleted = self.pdfs.delete_prefix(prefix).await?;
            let late = self.key.lock().unwrap().take();
            if let Some(key) = late {
                self.put(&key, b"late".to_vec()).await?;
            }
            Ok(deleted)
        }
    }

    #[tokio::test]
    async fn a_file_stored_during_the_purge_is_deleted_too() {
        let issued = Arc::new(FakeIssuedFormRepository::new(Arc::new(
            FakeTemplateRepository::default(),
        )));
        let late = pdf_key(company(), Uuid::from_u128(1));
        let store = Arc::new(LateFile {
            pdfs: FakePdfStore::default(),
            key: Mutex::new(Some(late)),
        });

        PurgeCompanyDataUseCase::new(issued, store.clone())
            .handle(
                &Actor::system(None, company()),
                PurgeCompanyDataRequest {
                    inbox: entry(Uuid::now_v7()),
                },
            )
            .await
            .unwrap();

        assert!(store.key.lock().unwrap().is_none());
        assert!(store.pdfs.keys().is_empty());
    }
}
