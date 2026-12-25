use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::card_number::{CARD_NAME_REFUSED, check_no_card_number};
use crate::enterprise::value_objects::text::NAME;

/// The name of a card that isn't the company's (ADR 0053 D9): only for what the company will not
/// pay back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonCardLabel {
    id: Uuid,
    company_id: Uuid,
    name: String,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct PersonCardLabelRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn written_name(text: &str) -> Result<String, DomainError> {
    let name = NAME.required(text)?;
    check_no_card_number(NAME.field, &name, CARD_NAME_REFUSED)?;
    Ok(name)
}

impl PersonCardLabel {
    pub fn new(company_id: Uuid, name: &str) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: written_name(name)?,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: PersonCardLabelRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            name: record.name,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Also after it was removed, so that a person's name can be taken out of what it paid.
    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = written_name(name)?;
        Ok(())
    }

    pub fn remove(&mut self) {
        self.deleted_at = Some(Utc::now());
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_card_number_is_refused_when_written_and_when_renamed() {
        let refused = |result: Result<(), DomainError>| {
            assert_eq!(
                result,
                Err(DomainError::Invalid {
                    field: "name",
                    message: CARD_NAME_REFUSED.to_string(),
                })
            );
        };
        refused(PersonCardLabel::new(Uuid::now_v7(), "Cartão 4111 1111 1111 1111").map(|_| ()));

        let mut label = PersonCardLabel::new(Uuid::now_v7(), "Cartão da Pessoa Exemplo").unwrap();
        refused(label.rename("4111-1111-1111-1111"));
        assert_eq!(label.name(), "Cartão da Pessoa Exemplo");
    }

    #[test]
    fn a_removed_label_can_still_be_renamed() {
        let mut label = PersonCardLabel::new(Uuid::now_v7(), "Cartão da Pessoa Exemplo").unwrap();
        label.remove();
        label.rename("Cartão de terceiro").unwrap();
        assert_eq!(label.name(), "Cartão de terceiro");
        assert!(label.is_removed());
    }
}
