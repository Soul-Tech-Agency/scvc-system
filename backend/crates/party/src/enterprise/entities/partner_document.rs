use std::cmp::Ordering;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, Document};
use uuid::Uuid;

use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

const MAX_UNIT_NAME_LENGTH: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDocument {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    unit_name: Option<String>,
    document: Document,
    state_registration: Option<StateRegistration>,
    address: Option<Address>,
    created_at: DateTime<Utc>,
    removed_at: Option<DateTime<Utc>>,
    version: i64,
}

pub struct PartnerDocumentRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub partner_id: Uuid,
    pub unit_name: Option<String>,
    pub document: Document,
    pub state_registration: Option<StateRegistration>,
    pub address: Option<Address>,
    pub created_at: DateTime<Utc>,
    pub removed_at: Option<DateTime<Utc>>,
    pub version: i64,
}

impl PartnerDocument {
    pub fn restore(record: PartnerDocumentRecord) -> Result<Self, DomainError> {
        if let Some(name) = &record.unit_name {
            let length = name.chars().count();
            if length == 0 || length > MAX_UNIT_NAME_LENGTH {
                return Err(DomainError::Invalid {
                    field: "unit_name",
                    message: "O nome da unidade deve ter entre 1 e 200 caracteres.".to_string(),
                });
            }
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            partner_id: record.partner_id,
            unit_name: record.unit_name,
            document: record.document,
            state_registration: record.state_registration,
            address: record.address,
            created_at: record.created_at,
            removed_at: record.removed_at,
            version: record.version,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn unit_name(&self) -> Option<&str> {
        self.unit_name.as_deref()
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn root(&self) -> &str {
        self.document.root()
    }

    pub fn state_registration(&self) -> Option<&StateRegistration> {
        self.state_registration.as_ref()
    }

    pub fn address(&self) -> Option<&Address> {
        self.address.as_ref()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn removed_at(&self) -> Option<DateTime<Utc>> {
        self.removed_at
    }

    pub fn is_active(&self) -> bool {
        self.removed_at.is_none()
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn display_order(&self, other: &Self) -> Ordering {
        let by_unit = match (&self.unit_name, &other.unit_name) {
            (Some(mine), Some(theirs)) => mine.cmp(theirs),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        by_unit
            .then_with(|| self.document.as_str().cmp(other.document.as_str()))
            .then_with(|| self.id.cmp(&other.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(document: &str, unit_name: Option<&str>) -> PartnerDocumentRecord {
        PartnerDocumentRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            unit_name: unit_name.map(str::to_string),
            document: Document::new(document).unwrap(),
            state_registration: None,
            address: None,
            created_at: shared_kernel::now(),
            removed_at: None,
            version: 0,
        }
    }

    fn document(value: &str, unit_name: Option<&str>) -> PartnerDocument {
        PartnerDocument::restore(record(value, unit_name)).unwrap()
    }

    #[test]
    fn restores_a_document_without_unit_name() {
        let restored = document("11444777000161", None);

        assert_eq!(restored.unit_name(), None);
        assert!(restored.is_active());
    }

    #[test]
    fn a_cnpj_document_has_its_first_eight_characters_as_root() {
        assert_eq!(document("11444777000161", None).root(), "11444777");
    }

    #[test]
    fn a_cpf_document_has_the_whole_cpf_as_root() {
        assert_eq!(document("52998224725", None).root(), "52998224725");
    }

    #[test]
    fn a_removed_document_is_not_active() {
        let mut removed = record("52998224725", None);
        let created_at = removed.created_at;
        let removed_at = shared_kernel::now();
        removed.removed_at = Some(removed_at);

        let restored = PartnerDocument::restore(removed).unwrap();

        assert!(!restored.is_active());
        assert_eq!(restored.removed_at(), Some(removed_at));
        assert_eq!(restored.created_at(), created_at);
    }

    #[test]
    fn rejects_an_empty_unit_name() {
        assert!(matches!(
            PartnerDocument::restore(record("52998224725", Some(""))),
            Err(DomainError::Invalid {
                field: "unit_name",
                ..
            })
        ));
    }

    #[test]
    fn accepts_a_unit_name_of_two_hundred_characters_counted_as_characters() {
        let name = "ã".repeat(200);

        assert_eq!(
            document("52998224725", Some(&name)).unit_name(),
            Some(name.as_str())
        );
    }

    #[test]
    fn rejects_a_unit_name_above_two_hundred_characters() {
        assert!(matches!(
            PartnerDocument::restore(record("52998224725", Some(&"a".repeat(201)))),
            Err(DomainError::Invalid {
                field: "unit_name",
                ..
            })
        ));
    }

    #[test]
    fn orders_by_unit_name_then_document_with_unnamed_last() {
        let mut documents = [
            document("11444777000242", None),
            document("11444777000161", None),
            document("11444777000323", Some("Unidade Norte")),
            document("11444777000404", Some("Fazenda A")),
        ];

        documents.sort_by(PartnerDocument::display_order);

        let order: Vec<&str> = documents.iter().map(|d| d.document().as_str()).collect();
        assert_eq!(
            order,
            [
                "11444777000404",
                "11444777000323",
                "11444777000161",
                "11444777000242"
            ]
        );
    }
}
