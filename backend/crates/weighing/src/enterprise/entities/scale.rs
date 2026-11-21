use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{micros, required};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scale {
    id: Uuid,
    company_id: Uuid,
    name: String,
    responsible_user_id: Uuid,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Scale {
    pub(crate) fn new(
        company_id: Uuid,
        name: &str,
        responsible_user_id: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: required("name", name)?,
            responsible_user_id,
            created_at: micros(Utc::now()),
            deleted_at: None,
        })
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        name: &str,
        responsible_user_id: Uuid,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            company_id,
            name: required("name", name)?,
            responsible_user_id,
            created_at,
            deleted_at,
        })
    }

    pub(crate) fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required("name", name)?;
        Ok(())
    }

    pub(crate) fn assign(&mut self, responsible_user_id: Uuid) {
        self.responsible_user_id = responsible_user_id;
    }

    pub(crate) fn remove(&mut self) {
        self.deleted_at = Some(micros(Utc::now()));
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn responsible_user_id(&self) -> Uuid {
        self.responsible_user_id
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn scale(company_id: Uuid) -> Scale {
        Scale::new(company_id, "Balança da matriz", Uuid::now_v7()).unwrap()
    }

    #[test]
    fn trims_the_name_and_requires_it() {
        let scale = Scale::new(Uuid::now_v7(), "  Balança 1 ", Uuid::now_v7()).unwrap();

        assert_eq!(scale.name(), "Balança 1");
        assert!(scale.deleted_at().is_none());
        assert!(matches!(
            Scale::new(Uuid::now_v7(), "  ", Uuid::now_v7()),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn renames_assigns_and_removes() {
        let mut scale = scale(Uuid::now_v7());
        let responsible = Uuid::now_v7();

        scale.rename("Filial").unwrap();
        scale.assign(responsible);
        scale.remove();

        assert_eq!(scale.name(), "Filial");
        assert_eq!(scale.responsible_user_id(), responsible);
        assert!(scale.deleted_at().is_some());
        assert!(scale.rename("").is_err());
    }
}
