use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::text::FIELD_NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    id: Uuid,
    company_id: Uuid,
    property_id: Option<Uuid>,
    name: String,
    area_m2: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct FieldRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub property_id: Option<Uuid>,
    pub name: String,
    pub area_m2: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn area(area_m2: i64) -> Result<i64, DomainError> {
    if area_m2 > 0 {
        Ok(area_m2)
    } else {
        Err(DomainError::Invalid {
            field: "area_m2",
            message: "A área deve ser maior que zero.".to_string(),
        })
    }
}

impl Field {
    pub fn new(
        company_id: Uuid,
        property_id: Option<Uuid>,
        name: &str,
        area_m2: i64,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            property_id,
            name: FIELD_NAME.required(name)?,
            area_m2: area(area_m2)?,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: FieldRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            property_id: record.property_id,
            name: FIELD_NAME.required(&record.name)?,
            area_m2: area(record.area_m2)?,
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

    pub fn property_id(&self) -> Option<Uuid> {
        self.property_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn area_m2(&self) -> i64 {
        self.area_m2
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
        self.name = FIELD_NAME.required(name)?;
        Ok(())
    }

    pub fn move_to(&mut self, property_id: Option<Uuid>) {
        self.property_id = property_id;
    }

    pub fn change_area(&mut self, area_m2: i64) -> Result<(), DomainError> {
        self.area_m2 = area(area_m2)?;
        Ok(())
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at.get_or_insert(at);
    }

    pub fn removed_error() -> DomainError {
        DomainError::Rule {
            code: "field_removed",
            message: "Este talhão foi removido.".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_100_alqueires_paulistas_as_2_420_000_square_meters() {
        let field = Field::new(Uuid::now_v7(), None, " Talhão A ", 2_420_000).unwrap();

        assert_eq!(field.name(), "Talhão A");
        assert_eq!(field.area_m2(), 2_420_000);
        assert_eq!(field.property_id(), None);
    }

    #[test]
    fn an_area_of_zero_or_below_is_invalid() {
        for area_m2 in [0, -1] {
            match Field::new(Uuid::now_v7(), None, "Talhão A", area_m2) {
                Err(DomainError::Invalid { field, message }) => {
                    assert_eq!(field, "area_m2");
                    assert_eq!(message, "A área deve ser maior que zero.");
                }
                other => panic!("expected an invalid area, got {other:?}"),
            }
        }
        let mut field = Field::new(Uuid::now_v7(), None, "Talhão A", 10_000).unwrap();
        assert!(field.change_area(0).is_err());
        assert_eq!(field.area_m2(), 10_000);
    }

    #[test]
    fn a_name_is_required() {
        assert!(matches!(
            Field::new(Uuid::now_v7(), None, " ", 10_000),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }
}
