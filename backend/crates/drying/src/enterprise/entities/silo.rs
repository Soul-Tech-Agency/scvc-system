use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::text::SILO_NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Silo {
    id: Uuid,
    company_id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct SiloRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Silo {
    pub fn new(company_id: Uuid, name: &str) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: SILO_NAME.required(name)?,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: SiloRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            name: record.name,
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

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = SILO_NAME.required(name)?;
        Ok(())
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at.get_or_insert(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_required_and_trimmed() {
        assert_eq!(
            Silo::new(Uuid::now_v7(), " Silo 3 ").unwrap().name(),
            "Silo 3"
        );
        assert!(matches!(
            Silo::new(Uuid::now_v7(), ""),
            Err(DomainError::Invalid { field: "name", message }) if message == "Informe o nome do silo."
        ));
    }
}
