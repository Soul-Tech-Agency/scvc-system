use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

use crate::application::repositories::traits::partner_document_repository::{
    DocumentSummary, DocumentWriteKind, DocumentsWrite, PartnerDocumentRepository,
};
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::entities::partner_document::PartnerDocument;

#[derive(Default)]
pub struct FakePartnerDocumentRepository {
    documents: Mutex<Vec<PartnerDocument>>,
    partners: Mutex<Vec<Partner>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakePartnerDocumentRepository {
    pub fn with(documents: Vec<PartnerDocument>) -> Self {
        Self {
            documents: Mutex::new(documents),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<PartnerDocument> {
        self.documents
            .lock()
            .unwrap()
            .iter()
            .find(|document| document.id() == id)
            .cloned()
    }

    pub fn all(&self) -> Vec<PartnerDocument> {
        self.documents.lock().unwrap().clone()
    }

    pub fn mirrored(&self) -> Vec<Partner> {
        self.partners.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn of(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        include_removed: bool,
    ) -> Vec<PartnerDocument> {
        let mut documents: Vec<PartnerDocument> = self
            .documents
            .lock()
            .unwrap()
            .iter()
            .filter(|document| {
                document.company_id() == company_id
                    && document.partner_id() == partner_id
                    && (include_removed || document.is_active())
            })
            .cloned()
            .collect();
        documents.sort_by(PartnerDocument::display_order);
        documents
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
            .of(company_id, partner_id, false)
            .into_iter()
            .find(|document| document.id() == id))
    }

    async fn list_by_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        include_removed: bool,
    ) -> Result<Vec<PartnerDocument>, RepositoryError> {
        Ok(self.of(company_id, partner_id, include_removed))
    }

    async fn summaries(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        document_prefix: Option<&str>,
    ) -> Result<HashMap<Uuid, DocumentSummary>, RepositoryError> {
        Ok(partner_ids
            .iter()
            .map(|partner_id| {
                let active = self.of(company_id, *partner_id, false);
                let matched = document_prefix.and_then(|prefix| {
                    active
                        .iter()
                        .find(|document| document.document().as_str().starts_with(prefix))
                        .cloned()
                });
                (
                    *partner_id,
                    DocumentSummary {
                        count: active.len() as i64,
                        matched,
                    },
                )
            })
            .collect())
    }

    async fn holder(
        &self,
        company_id: Uuid,
        document: &Document,
        except_partner: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(self
            .documents
            .lock()
            .unwrap()
            .iter()
            .find(|stored| {
                stored.is_active()
                    && stored.company_id() == company_id
                    && stored.partner_id() != except_partner
                    && stored.document() == document
            })
            .map(PartnerDocument::partner_id))
    }

    async fn write(&self, write: DocumentsWrite<'_>) -> Result<(), RepositoryError> {
        let partner = write.partner;
        let mut seen: Vec<(Uuid, i64)> = self
            .of(partner.company_id(), partner.id(), false)
            .iter()
            .map(|document| (document.id(), document.version()))
            .collect();
        seen.sort();
        if seen != write.seen {
            return Err(RepositoryError::Conflict(
                "party.partner_documents".to_string(),
            ));
        }
        let mut documents = self.documents.lock().unwrap();
        match write.kind {
            DocumentWriteKind::Insert => documents.push(write.document.clone()),
            DocumentWriteKind::Update | DocumentWriteKind::Renumber(_) => {
                let Some(stored) = documents
                    .iter_mut()
                    .find(|stored| stored.id() == write.document.id())
                else {
                    return Err(RepositoryError::Conflict(
                        "party.partner_documents".to_string(),
                    ));
                };
                if stored.version() != write.document.version() {
                    return Err(RepositoryError::Conflict(
                        "party.partner_documents.version".to_string(),
                    ));
                }
                *stored = write.document.clone().with_next_version();
            }
        }
        if let DocumentWriteKind::Renumber(kept) = write.kind {
            documents.push(kept.clone());
        }
        let mut partners = self.partners.lock().unwrap();
        partners.retain(|stored| stored.id() != partner.id());
        partners.push(partner.clone());
        self.actions.lock().unwrap().push(write.action.clone());
        Ok(())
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

        let listed = repository
            .list_by_partner(company, partner, false)
            .await
            .unwrap();
        let all = repository
            .list_by_partner(company, partner, true)
            .await
            .unwrap();

        let values: Vec<&str> = listed.iter().map(|d| d.document().as_str()).collect();
        assert_eq!(values, ["11444777000242", "11444777000161"]);
        assert_eq!(all.len(), 3);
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
