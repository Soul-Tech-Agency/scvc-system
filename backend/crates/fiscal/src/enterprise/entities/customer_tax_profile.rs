use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;
use crate::enterprise::value_objects::text::NAME;

pub const SYSTEM_PROFILES: [SystemTaxProfile; 3] = [
    SystemTaxProfile::RuralProducer,
    SystemTaxProfile::Taxpayer,
    SystemTaxProfile::NonTaxpayer,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerTaxProfile {
    id: Uuid,
    company_id: Uuid,
    name: String,
    system_key: Option<SystemTaxProfile>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct CustomerTaxProfileRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub system_key: Option<SystemTaxProfile>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl CustomerTaxProfile {
    pub fn new(company_id: Uuid, name: &str) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: NAME.required(name)?,
            system_key: None,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn system(company_id: Uuid, key: SystemTaxProfile) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            name: key.default_name().to_string(),
            system_key: Some(key),
            created_at: Utc::now(),
            deleted_at: None,
        }
    }

    #[cfg(test)]
    pub fn defaults(company_id: Uuid) -> Vec<Self> {
        SYSTEM_PROFILES
            .iter()
            .map(|key| Self::system(company_id, *key))
            .collect()
    }

    pub fn restore(record: CustomerTaxProfileRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: NAME.required(&record.name)?,
            system_key: record.system_key,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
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

    pub fn system_key(&self) -> Option<SystemTaxProfile> {
        self.system_key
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
        self.name = NAME.required(name)?;
        Ok(())
    }

    pub fn remove(&mut self) -> Result<(), DomainError> {
        if self.system_key.is_some() {
            return Err(DomainError::Rule {
                code: "system_tax_profile",
                message: "Este perfil é do sistema: pode ser renomeado, mas não removido."
                    .to_string(),
            });
        }
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_company_starts_with_the_three_system_profiles() {
        let company_id = Uuid::now_v7();
        let defaults = CustomerTaxProfile::defaults(company_id);

        assert_eq!(
            defaults
                .iter()
                .map(|profile| (profile.name(), profile.system_key()))
                .collect::<Vec<_>>(),
            [
                ("Produtor rural", Some(SystemTaxProfile::RuralProducer)),
                (
                    "Empresa contribuinte do ICMS",
                    Some(SystemTaxProfile::Taxpayer)
                ),
                ("Não contribuinte", Some(SystemTaxProfile::NonTaxpayer)),
            ]
        );
        assert!(
            defaults
                .iter()
                .all(|profile| profile.company_id() == company_id)
        );
    }

    #[test]
    fn a_system_profile_can_be_renamed_but_not_removed() {
        let mut profile =
            CustomerTaxProfile::system(Uuid::now_v7(), SystemTaxProfile::RuralProducer);

        profile.rename("Produtor rural (CPF)").unwrap();

        assert_eq!(profile.name(), "Produtor rural (CPF)");
        assert!(matches!(
            profile.remove(),
            Err(DomainError::Rule {
                code: "system_tax_profile",
                ..
            })
        ));
        assert!(!profile.is_removed());
    }

    #[test]
    fn a_profile_the_company_added_can_be_removed() {
        let mut profile = CustomerTaxProfile::new(Uuid::now_v7(), "Cooperativa").unwrap();

        profile.remove().unwrap();

        assert!(profile.is_removed());
        assert_eq!(profile.system_key(), None);
    }

    #[test]
    fn the_name_is_required() {
        assert!(matches!(
            CustomerTaxProfile::new(Uuid::now_v7(), " "),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }
}
