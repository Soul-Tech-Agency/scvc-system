use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::text::{DRYER_NAME, TEMPERATURE_NAMES};

pub const DEFAULT_TEMPERATURE_NAMES: [&str; 3] =
    ["Temperatura 1", "Temperatura 2", "Temperatura 3"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dryer {
    id: Uuid,
    company_id: Uuid,
    name: String,
    temperature_names: [String; 3],
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct DryerRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub temperature_names: [String; 3],
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn temperature_names(names: &[String; 3]) -> Result<[String; 3], DomainError> {
    Ok([
        TEMPERATURE_NAMES[0].required(&names[0])?,
        TEMPERATURE_NAMES[1].required(&names[1])?,
        TEMPERATURE_NAMES[2].required(&names[2])?,
    ])
}

impl Dryer {
    pub fn new(
        company_id: Uuid,
        name: &str,
        names: Option<&[String; 3]>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: DRYER_NAME.required(name)?,
            temperature_names: match names {
                Some(names) => temperature_names(names)?,
                None => DEFAULT_TEMPERATURE_NAMES.map(str::to_string),
            },
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: DryerRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            name: record.name,
            temperature_names: record.temperature_names,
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

    pub fn temperature_names(&self) -> &[String; 3] {
        &self.temperature_names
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
        self.name = DRYER_NAME.required(name)?;
        Ok(())
    }

    pub fn rename_temperatures(&mut self, names: &[String; 3]) -> Result<(), DomainError> {
        self.temperature_names = temperature_names(names)?;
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
    fn a_new_dryer_has_the_default_temperature_names() {
        let dryer = Dryer::new(Uuid::now_v7(), " Secador 1 ", None).unwrap();

        assert_eq!(dryer.name(), "Secador 1");
        assert_eq!(
            dryer.temperature_names(),
            &DEFAULT_TEMPERATURE_NAMES.map(str::to_string)
        );
        assert!(!dryer.is_removed());
    }

    #[test]
    fn each_temperature_name_is_required_and_trimmed() {
        let names = ["Entrada ".to_string(), "Massa".to_string(), " ".to_string()];

        assert!(matches!(
            Dryer::new(Uuid::now_v7(), "Secador 1", Some(&names)),
            Err(DomainError::Invalid {
                field: "temperature_names.2",
                ..
            })
        ));

        let mut dryer = Dryer::new(Uuid::now_v7(), "Secador 1", None).unwrap();
        dryer
            .rename_temperatures(&[
                "Entrada ".to_string(),
                "Massa".to_string(),
                "Saída".to_string(),
            ])
            .unwrap();
        assert_eq!(dryer.temperature_names()[0], "Entrada");
    }

    #[test]
    fn remove_keeps_the_first_removal_time() {
        let mut dryer = Dryer::new(Uuid::now_v7(), "Secador 1", None).unwrap();
        let first = Utc::now();

        dryer.remove(first);
        dryer.remove(first + chrono::Duration::hours(1));

        assert_eq!(dryer.deleted_at(), Some(first));
    }
}
