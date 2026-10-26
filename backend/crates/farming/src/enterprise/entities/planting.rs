use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::field::Field;
use crate::enterprise::value_objects::text::CULTIVAR;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planting {
    id: Uuid,
    company_id: Uuid,
    field_id: Uuid,
    harvest_id: Uuid,
    planted_area_m2: i64,
    planted_on: Option<NaiveDate>,
    cultivar: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct PlantingRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub field_id: Uuid,
    pub harvest_id: Uuid,
    pub planted_area_m2: i64,
    pub planted_on: Option<NaiveDate>,
    pub cultivar: Option<String>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub struct NewPlanting<'a> {
    pub field: &'a Field,
    pub harvest_id: Uuid,
    pub planted_area_m2: Option<i64>,
    pub planted_on: Option<NaiveDate>,
    pub cultivar: Option<&'a str>,
}

fn invalid_area(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "planted_area_m2",
        message: message.to_string(),
    }
}

fn positive(planted_area_m2: i64) -> Result<i64, DomainError> {
    if planted_area_m2 > 0 {
        Ok(planted_area_m2)
    } else {
        Err(invalid_area("Informe a área plantada."))
    }
}

fn within(planted_area_m2: i64, field: &Field) -> Result<i64, DomainError> {
    if positive(planted_area_m2)? > field.area_m2() {
        return Err(invalid_area(
            "A área plantada não pode passar da área do talhão.",
        ));
    }
    Ok(planted_area_m2)
}

impl Planting {
    pub fn new(new: NewPlanting<'_>) -> Result<Self, DomainError> {
        if new.field.is_removed() {
            return Err(Field::removed_error());
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.field.company_id(),
            field_id: new.field.id(),
            harvest_id: new.harvest_id,
            planted_area_m2: within(
                new.planted_area_m2.unwrap_or(new.field.area_m2()),
                new.field,
            )?,
            planted_on: new.planted_on,
            cultivar: CULTIVAR.optional(new.cultivar)?,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: PlantingRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            field_id: record.field_id,
            harvest_id: record.harvest_id,
            planted_area_m2: positive(record.planted_area_m2)?,
            planted_on: record.planted_on,
            cultivar: CULTIVAR.optional(record.cultivar.as_deref())?,
            version: record.version,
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

    pub fn field_id(&self) -> Uuid {
        self.field_id
    }

    pub fn harvest_id(&self) -> Uuid {
        self.harvest_id
    }

    pub fn planted_area_m2(&self) -> i64 {
        self.planted_area_m2
    }

    pub fn planted_on(&self) -> Option<NaiveDate> {
        self.planted_on
    }

    pub fn cultivar(&self) -> Option<&str> {
        self.cultivar.as_deref()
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

    pub fn change_planted_area(
        &mut self,
        planted_area_m2: i64,
        field: &Field,
    ) -> Result<(), DomainError> {
        self.planted_area_m2 = within(planted_area_m2, field)?;
        Ok(())
    }

    pub fn change_planted_on(&mut self, planted_on: Option<NaiveDate>) {
        self.planted_on = planted_on;
    }

    pub fn change_cultivar(&mut self, cultivar: Option<&str>) -> Result<(), DomainError> {
        self.cultivar = CULTIVAR.optional(cultivar)?;
        Ok(())
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at.get_or_insert(at);
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }

    pub fn in_use_error() -> DomainError {
        DomainError::Rule {
            code: "planting_in_use",
            message: "O plantio já tem aplicações, colheitas ou despesas e não pode ser removido."
                .to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(area_m2: i64) -> Field {
        Field::new(Uuid::now_v7(), None, "Talhão A", area_m2).unwrap()
    }

    fn new(field: &Field, planted_area_m2: Option<i64>) -> NewPlanting<'_> {
        NewPlanting {
            field,
            harvest_id: Uuid::now_v7(),
            planted_area_m2,
            planted_on: None,
            cultivar: None,
        }
    }

    fn message_of(result: Result<Planting, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "planted_area_m2");
                message
            }
            other => panic!("expected an invalid planted area, got {other:?}"),
        }
    }

    #[test]
    fn the_planted_area_starts_as_the_fields_and_may_be_lower() {
        let field = field(2_420_000);

        let whole = Planting::new(new(&field, None)).unwrap();
        let part = Planting::new(new(&field, Some(1_210_000))).unwrap();

        assert_eq!(whole.planted_area_m2(), 2_420_000);
        assert_eq!(whole.field_id(), field.id());
        assert_eq!(whole.company_id(), field.company_id());
        assert_eq!(part.planted_area_m2(), 1_210_000);
    }

    #[test]
    fn a_planted_area_above_the_fields_or_not_positive_is_invalid() {
        let field = field(2_420_000);

        assert_eq!(
            message_of(Planting::new(new(&field, Some(2_420_001)))),
            "A área plantada não pode passar da área do talhão."
        );
        assert_eq!(
            message_of(Planting::new(new(&field, Some(0)))),
            "Informe a área plantada."
        );
    }

    #[test]
    fn a_removed_field_takes_no_new_planting() {
        let mut field = field(10_000);
        field.remove(Utc::now());

        assert!(matches!(
            Planting::new(new(&field, None)),
            Err(DomainError::Rule {
                code: "field_removed",
                ..
            })
        ));
    }

    #[test]
    fn the_cultivar_is_trimmed_and_optional() {
        let field = field(10_000);
        let mut planting = Planting::new(NewPlanting {
            cultivar: Some(" TMG 7063 "),
            ..new(&field, None)
        })
        .unwrap();

        assert_eq!(planting.cultivar(), Some("TMG 7063"));
        planting.change_cultivar(Some("  ")).unwrap();
        assert_eq!(planting.cultivar(), None);
    }

    #[test]
    fn a_change_of_the_planted_area_stays_within_the_field() {
        let field = field(10_000);
        let mut planting = Planting::new(new(&field, None)).unwrap();

        assert!(planting.change_planted_area(10_001, &field).is_err());
        planting.change_planted_area(5_000, &field).unwrap();

        assert_eq!(planting.planted_area_m2(), 5_000);
    }
}
