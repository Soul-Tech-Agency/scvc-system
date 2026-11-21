use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::required_text;
use crate::enterprise::value_objects::rules::system_category;
use crate::enterprise::value_objects::{CategoryKind, SystemCategory};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Category {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: CategoryKind,
    system_key: Option<SystemCategory>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Category {
    pub(crate) fn new(
        company_id: Uuid,
        name: &str,
        kind: CategoryKind,
        system_key: Option<SystemCategory>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::restore(
            Uuid::now_v7(),
            company_id,
            name,
            kind,
            system_key,
            now,
            None,
        )
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        name: &str,
        kind: CategoryKind,
        system_key: Option<SystemCategory>,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        if system_key.is_some_and(|key| key.kind() != kind) {
            return Err(DomainError::invalid("kind", "Tipo de categoria inválido."));
        }
        Ok(Self {
            id,
            company_id,
            name: required_text("name", name)?,
            kind,
            system_key,
            created_at,
            deleted_at,
        })
    }

    pub(crate) fn defaults(company_id: Uuid, now: DateTime<Utc>) -> Vec<Category> {
        let system = SystemCategory::ALL.into_iter().map(|key| Self {
            id: Uuid::now_v7(),
            company_id,
            name: key.default_name().to_string(),
            kind: key.kind(),
            system_key: Some(key),
            created_at: now,
            deleted_at: None,
        });
        let suggested = crate::enterprise::value_objects::SUGGESTED_CATEGORIES
            .into_iter()
            .map(|(name, kind)| Self {
                id: Uuid::now_v7(),
                company_id,
                name: name.to_string(),
                kind,
                system_key: None,
                created_at: now,
                deleted_at: None,
            });
        system.chain(suggested).collect()
    }

    pub(crate) fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required_text("name", name)?;
        Ok(())
    }

    pub(crate) fn remove(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        if self.system_key.is_some() {
            return Err(system_category());
        }
        self.deleted_at = Some(now);
        Ok(())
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

    pub(crate) fn kind(&self) -> CategoryKind {
        self.kind
    }

    pub(crate) fn system_key(&self) -> Option<SystemCategory> {
        self.system_key
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_have_four_system_categories_and_seven_suggestions() {
        let defaults = Category::defaults(Uuid::now_v7(), Utc::now());
        assert_eq!(defaults.len(), 11);
        assert_eq!(
            defaults.iter().filter(|c| c.system_key().is_some()).count(),
            4
        );
        assert!(
            defaults
                .iter()
                .any(|c| c.name() == "Outras receitas" && c.kind() == CategoryKind::Income)
        );
    }

    #[test]
    fn a_system_category_is_renamed_but_never_removed() {
        let mut defaults = Category::defaults(Uuid::now_v7(), Utc::now());
        let freight = &mut defaults[2];
        freight.rename("Fretes").unwrap();
        assert_eq!(freight.name(), "Fretes");
        assert!(matches!(
            freight.remove(Utc::now()),
            Err(DomainError::Rule {
                code: "system_category",
                ..
            })
        ));
        let mut energy = defaults.pop().unwrap();
        assert!(energy.remove(Utc::now()).is_ok());
    }

    #[test]
    fn a_system_key_needs_its_kind() {
        assert!(
            Category::new(
                Uuid::now_v7(),
                "Frete",
                CategoryKind::Income,
                Some(SystemCategory::Freight),
                Utc::now()
            )
            .is_err()
        );
    }
}
