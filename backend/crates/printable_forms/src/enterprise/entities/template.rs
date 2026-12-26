use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::text::normalize_for_search;
use uuid::Uuid;

use crate::enterprise::services::document_validation::unprintable_offset;
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::template_kind::TemplateKind;
use crate::enterprise::value_objects::template_limits::{TemplateLimits, pt_br_count};

pub const NAME_MISSING: &str = "Informe o nome do modelo.";
pub const NAME_UNPRINTABLE: &str = "O nome tem caracteres que não podem ser usados.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateName {
    value: String,
    key: String,
}

impl TemplateName {
    pub fn new(raw: &str) -> Result<Self, DomainError> {
        let value = raw.trim().to_string();
        let invalid = |message: String| DomainError::Invalid {
            field: "name",
            message,
        };
        if value.is_empty() {
            return Err(invalid(NAME_MISSING.to_string()));
        }
        let max = TemplateLimits::CURRENT.lengths.name;
        if value.chars().count() > max {
            return Err(invalid(format!(
                "O nome pode ter no máximo {} caracteres.",
                pt_br_count(max as u64)
            )));
        }
        if unprintable_offset(&value, &|_| None).is_some() {
            return Err(invalid(NAME_UNPRINTABLE.to_string()));
        }
        let normalized = normalize_for_search(&value);
        let key = if normalized.is_empty() {
            value.to_lowercase()
        } else {
            normalized
        };
        Ok(TemplateName { value, key })
    }

    pub fn copy_of(source: &TemplateName) -> String {
        format!("{} (cópia)", source.value)
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    pub fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionStatus {
    Draft,
    Published,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateVersion {
    pub number: i32,
    pub status: VersionStatus,
    pub definition: DocumentDefinition,
    pub layout_revision: Option<i32>,
    pub published_at: Option<DateTime<Utc>>,
    pub published_by: Option<Uuid>,
    pub row_version: i64,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Uuid,
    pub edited_by_assistant: bool,
    /// The SHA-256 of the definition as the database stores it; absent until it is stored.
    pub definition_hash: Option<String>,
}

/// Which content of a draft was read (ADR 0035 A3.9): the number and the row version alone start
/// again when a draft is discarded and another one opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftIdentity {
    pub number: i32,
    pub row_version: i64,
    pub definition_hash: String,
}

impl TemplateVersion {
    pub fn identity(&self) -> Option<DraftIdentity> {
        Some(DraftIdentity {
            number: self.number,
            row_version: self.row_version,
            definition_hash: self.definition_hash.clone()?,
        })
    }

    pub fn draft(number: i32, definition: DocumentDefinition, by: Uuid, at: DateTime<Utc>) -> Self {
        TemplateVersion {
            number,
            status: VersionStatus::Draft,
            definition,
            layout_revision: None,
            published_at: None,
            published_by: None,
            row_version: 1,
            updated_at: at,
            updated_by: by,
            edited_by_assistant: false,
            definition_hash: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub kind: TemplateKind,
    pub name: TemplateName,
    pub archived_at: Option<DateTime<Utc>>,
    pub copied_from_id: Option<Uuid>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    record: TemplateRecord,
}

impl Template {
    pub fn new(
        company_id: Uuid,
        kind: TemplateKind,
        name: TemplateName,
        copied_from_id: Option<Uuid>,
        created_by: Uuid,
        created_at: DateTime<Utc>,
    ) -> Self {
        Template {
            record: TemplateRecord {
                id: Uuid::now_v7(),
                company_id,
                kind,
                name,
                archived_at: None,
                copied_from_id,
                created_by,
                created_at,
            },
        }
    }

    pub fn restore(record: TemplateRecord) -> Self {
        Template { record }
    }

    pub fn id(&self) -> Uuid {
        self.record.id
    }

    pub fn company_id(&self) -> Uuid {
        self.record.company_id
    }

    pub fn kind(&self) -> TemplateKind {
        self.record.kind
    }

    pub fn name(&self) -> &TemplateName {
        &self.record.name
    }

    pub fn archived_at(&self) -> Option<DateTime<Utc>> {
        self.record.archived_at
    }

    pub fn is_archived(&self) -> bool {
        self.record.archived_at.is_some()
    }

    pub fn copied_from_id(&self) -> Option<Uuid> {
        self.record.copied_from_id
    }

    pub fn created_by(&self) -> Uuid {
        self.record.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.record.created_at
    }

    pub fn rename(&mut self, name: TemplateName) {
        self.record.name = name;
    }

    pub fn archive(&mut self, at: DateTime<Utc>) {
        self.record.archived_at.get_or_insert(at);
    }

    pub fn reactivate(&mut self) {
        self.record.archived_at = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateState {
    pub template: Template,
    pub published: Option<TemplateVersion>,
    pub draft: Option<TemplateVersion>,
    pub issued_count: i64,
}

impl TemplateState {
    pub fn usable(&self) -> bool {
        self.published.is_some() && !self.template.is_archived()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(raw: &str) -> String {
        match TemplateName::new(raw) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "name");
                message
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_name_is_trimmed_and_keyed_ignoring_case_and_accents() {
        let name = TemplateName::new("  Contrato de Compra  ").unwrap();
        assert_eq!(name.as_str(), "Contrato de Compra");
        assert_eq!(name.key(), "contrato de compra");
        assert_eq!(
            TemplateName::new("CONTRATO DE COMPRA").unwrap().key(),
            name.key()
        );
    }

    #[test]
    fn a_name_is_required_and_at_most_sixty_characters() {
        assert_eq!(message("   "), NAME_MISSING);
        assert!(TemplateName::new(&"ç".repeat(60)).is_ok());
        assert_eq!(
            message(&"ç".repeat(61)),
            "O nome pode ter no máximo 60 caracteres."
        );
    }

    #[test]
    fn a_name_refuses_control_and_invisible_characters() {
        assert_eq!(message("Con\ttrato"), NAME_UNPRINTABLE);
        assert_eq!(message("Con\u{200B}trato"), NAME_UNPRINTABLE);
    }

    #[test]
    fn a_name_without_letters_or_digits_keys_by_its_text() {
        assert_eq!(TemplateName::new("!!!").unwrap().key(), "!!!");
        assert_ne!(
            TemplateName::new("!!!").unwrap().key(),
            TemplateName::new("???").unwrap().key()
        );
    }

    #[test]
    fn the_copy_name_adds_copia() {
        let name = TemplateName::new("Ficha de Compra").unwrap();
        assert_eq!(TemplateName::copy_of(&name), "Ficha de Compra (cópia)");
    }

    #[test]
    fn archiving_keeps_the_first_time_and_reactivating_clears_it() {
        let at = Utc::now();
        let mut template = Template::new(
            Uuid::nil(),
            TemplateKind::Document,
            TemplateName::new("A").unwrap(),
            None,
            Uuid::nil(),
            at,
        );
        template.archive(at);
        template.archive(at + chrono::Duration::hours(1));
        assert_eq!(template.archived_at(), Some(at));
        template.reactivate();
        assert!(!template.is_archived());
    }
}
