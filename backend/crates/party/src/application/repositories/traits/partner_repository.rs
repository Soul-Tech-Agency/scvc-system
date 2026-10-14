use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::{Document, PartnerType};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::partner::Partner;
use crate::enterprise::value_objects::partner::normalized_name::NormalizedName;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerSearch {
    pub name: NormalizedName,
    pub document: Option<String>,
}

impl PartnerSearch {
    pub fn new(term: &str) -> Option<Self> {
        let name = NormalizedName::new(term);
        if name.is_empty() {
            return None;
        }

        let document: String = term
            .chars()
            .filter(|character| !matches!(character, '.' | '-' | '/' | ' '))
            .collect::<String>()
            .to_uppercase();
        let document = (!document.is_empty()
            && document.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .then_some(document);

        Some(Self { name, document })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartnerFilter {
    pub partner_type: Option<PartnerType>,
    pub search: Option<PartnerSearch>,
}

#[async_trait]
pub trait PartnerRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError>;

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerFilter,
        page: &PageRequest,
    ) -> Result<Page<Partner>, RepositoryError>;

    async fn document_taken(
        &self,
        company_id: Uuid,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_term_is_no_search() {
        assert_eq!(PartnerSearch::new("  .- "), None);
    }

    #[test]
    fn a_name_term_is_normalized() {
        let search = PartnerSearch::new("JOÃO").unwrap();

        assert_eq!(search.name.as_str(), "joao");
        assert_eq!(search.document, None);
    }

    #[test]
    fn a_masked_document_term_loses_its_punctuation() {
        let search = PartnerSearch::new("529.982.247").unwrap();

        assert_eq!(search.document.as_deref(), Some("529982247"));
    }

    #[test]
    fn a_term_with_like_wildcards_is_no_document_term() {
        assert_eq!(PartnerSearch::new("12%").unwrap().document, None);
    }
}
