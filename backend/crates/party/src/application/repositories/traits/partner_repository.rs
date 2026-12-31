use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::value_objects::{Document, PartnerType};
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_purge_guard::PartnerPurgeGuard;
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::value_objects::partner::normalized_name::NormalizedName;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerSearch {
    pub name: NormalizedName,
    pub document: Option<String>,
    pub phone: Option<String>,
}

/// A partner's name, removed or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerName {
    pub id: Uuid,
    pub name: String,
    pub removed: bool,
}

const MIN_PHONE_DIGITS: usize = 4;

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

        let phone_digits: String = term.chars().filter(char::is_ascii_digit).collect();
        let phone = (phone_digits.len() >= MIN_PHONE_DIGITS
            && term
                .chars()
                .all(|character| character.is_ascii_digit() || " ()-.+".contains(character)))
        .then_some(phone_digits);

        Some(Self {
            name,
            document,
            phone,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartnerFilter {
    pub partner_type: Option<PartnerType>,
    pub search: Option<PartnerSearch>,
    pub incomplete: Option<bool>,
    /// Leaves out the partners of type `employee` and these ones.
    pub without_employees: Option<Vec<Uuid>>,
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

    /// The names of the company's partners among `ids`, the removed ones included.
    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PartnerName>, RepositoryError>;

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

    /// `register`, claiming the attempt first.
    async fn register_attempt(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        attempt: &Attempt,
    ) -> Result<(), RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    /// `read_document` is his `document` when he was read. A conflict when it isn't the stored one
    /// anymore: his fiscal documents changed meanwhile, and this write would undo that change.
    async fn save(
        &self,
        partner: &Partner,
        read_document: Option<&Document>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// `save` of an edit. A conflict too when any other data of his isn't as in `previous`, how he was
    /// read, anymore.
    async fn update(
        &self,
        previous: &Partner,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        guard: &PartnerPurgeGuard,
    ) -> Result<(), UseCaseError>;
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
    fn a_phone_term_keeps_its_digits_from_four_on() {
        assert_eq!(
            PartnerSearch::new("(14) 98888-7").unwrap().phone.as_deref(),
            Some("14988887")
        );
        assert_eq!(
            PartnerSearch::new("+55 14 9").unwrap().phone.as_deref(),
            Some("55149")
        );
        assert_eq!(PartnerSearch::new("149").unwrap().phone, None);
        assert_eq!(PartnerSearch::new("joao 1499").unwrap().phone, None);
        assert_eq!(PartnerSearch::new("1499%").unwrap().phone, None);
    }

    #[test]
    fn a_term_with_like_wildcards_is_no_document_term() {
        assert_eq!(PartnerSearch::new("12%").unwrap().document, None);
    }
}
