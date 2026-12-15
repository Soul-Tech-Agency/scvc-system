use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::partner_document_repository::PartnerDocumentRepository;
use crate::enterprise::entities::partner_document::PartnerDocument;

#[derive(Default)]
pub struct FakePartnerDocumentRepository {
    documents: Mutex<Vec<PartnerDocument>>,
}

impl FakePartnerDocumentRepository {
    pub fn with(documents: Vec<PartnerDocument>) -> Self {
        Self {
            documents: Mutex::new(documents),
        }
    }

    fn active_of(&self, company_id: Uuid, partner_id: Uuid) -> Vec<PartnerDocument> {
        self.documents
            .lock()
            .unwrap()
            .iter()
            .filter(|document| {
                document.company_id() == company_id
                    && document.partner_id() == partner_id
                    && document.is_active()
            })
            .cloned()
            .collect()
    }
}

#[async_trait]
impl PartnerDocumentRepository for FakePartnerDocumentRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerDocument>, RepositoryError> {
        Ok(self
            .active_of(company_id, partner_id)
            .into_iter()
            .find(|document| document.id() == id))
    }

    async fn list_by_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerDocument>, RepositoryError> {
        let mut documents = self.active_of(company_id, partner_id);
        documents.sort_by(PartnerDocument::display_order);
        Ok(documents)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Document;

    use super::*;
    use crate::enterprise::entities::partner_document::PartnerDocumentRecord;

    fn document(
        company_id: Uuid,
        partner_id: Uuid,
        value: &str,
        unit_name: Option<&str>,
        removed: bool,
    ) -> PartnerDocument {
        PartnerDocument::restore(PartnerDocumentRecord {
            id: Uuid::now_v7(),
            company_id,
            partner_id,
            unit_name: unit_name.map(str::to_string),
            document: Document::new(value).unwrap(),
            state_registration: None,
            address: None,
            created_at: shared_kernel::now(),
            removed_at: removed.then(shared_kernel::now),
            version: 0,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn lists_the_active_documents_of_the_partner_in_display_order() {
        let company = Uuid::now_v7();
        let partner = Uuid::now_v7();
        let repository = FakePartnerDocumentRepository::with(vec![
            document(company, partner, "11444777000161", None, false),
            document(company, partner, "11444777000242", Some("Fazenda A"), false),
            document(company, partner, "11444777000323", None, true),
            document(company, Uuid::now_v7(), "11444777000404", None, false),
            document(Uuid::now_v7(), partner, "11222333000181", None, false),
        ]);

        let listed = repository.list_by_partner(company, partner).await.unwrap();

        let values: Vec<&str> = listed.iter().map(|d| d.document().as_str()).collect();
        assert_eq!(values, ["11444777000242", "11444777000161"]);
    }

    #[tokio::test]
    async fn finds_a_document_only_through_its_own_partner_and_company() {
        let company = Uuid::now_v7();
        let partner = Uuid::now_v7();
        let stored = document(company, partner, "11444777000161", None, false);
        let id = stored.id();
        let repository = FakePartnerDocumentRepository::with(vec![stored]);

        assert!(
            repository
                .find_by_id(company, partner, id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            repository
                .find_by_id(company, Uuid::now_v7(), id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_by_id(Uuid::now_v7(), partner, id)
                .await
                .unwrap()
                .is_none()
        );
    }
}
