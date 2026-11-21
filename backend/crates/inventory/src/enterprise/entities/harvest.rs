use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{micros, required_name};
use crate::enterprise::value_objects::Crop;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Harvest {
    id: Uuid,
    company_id: Uuid,
    name: String,
    crop: Crop,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

fn valid_period(starts_on: NaiveDate, ends_on: NaiveDate) -> Result<(), DomainError> {
    if ends_on < starts_on {
        return Err(DomainError::invalid(
            "ends_on",
            "O fim da safra não pode ser antes do início.",
        ));
    }
    Ok(())
}

impl Harvest {
    pub(crate) fn new(
        company_id: Uuid,
        name: &str,
        crop: Crop,
        starts_on: NaiveDate,
        ends_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        valid_period(starts_on, ends_on)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: required_name(name)?,
            crop,
            starts_on,
            ends_on,
            created_at: micros(Utc::now()),
            deleted_at: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        name: &str,
        crop: Crop,
        starts_on: NaiveDate,
        ends_on: NaiveDate,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        let mut harvest = Self::new(company_id, name, crop, starts_on, ends_on)?;
        harvest.id = id;
        harvest.created_at = created_at;
        harvest.deleted_at = deleted_at;
        Ok(harvest)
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

    pub(crate) fn crop(&self) -> Crop {
        self.crop
    }

    pub(crate) fn starts_on(&self) -> NaiveDate {
        self.starts_on
    }

    pub(crate) fn ends_on(&self) -> NaiveDate {
        self.ends_on
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub(crate) fn update(
        &mut self,
        name: &str,
        starts_on: NaiveDate,
        ends_on: NaiveDate,
    ) -> Result<(), DomainError> {
        valid_period(starts_on, ends_on)?;
        self.name = required_name(name)?;
        self.starts_on = starts_on;
        self.ends_on = ends_on;
        Ok(())
    }

    pub(crate) fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at = Some(micros(at));
    }

    #[cfg(test)]
    pub(crate) fn contains(&self, date: NaiveDate) -> bool {
        self.starts_on <= date && date <= self.ends_on
    }

    #[cfg(test)]
    pub(crate) fn overlaps(&self, other: &Harvest) -> bool {
        self.id != other.id
            && self.company_id == other.company_id
            && self.crop == other.crop
            && self.deleted_at.is_none()
            && other.deleted_at.is_none()
            && self.starts_on <= other.ends_on
            && other.starts_on <= self.ends_on
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn date(value: &str) -> NaiveDate {
        value.parse().unwrap()
    }

    pub(crate) fn soybean_2025(company_id: Uuid) -> Harvest {
        Harvest::new(
            company_id,
            "Soja 2025/26",
            Crop::Soybean,
            date("2025-09-01"),
            date("2026-04-30"),
        )
        .unwrap()
    }

    #[test]
    fn rejects_an_end_before_the_start() {
        assert!(matches!(
            Harvest::new(
                Uuid::now_v7(),
                "Soja",
                Crop::Soybean,
                date("2026-01-02"),
                date("2026-01-01")
            ),
            Err(DomainError::Invalid {
                field: "ends_on",
                ..
            })
        ));
    }

    #[test]
    fn a_one_day_harvest_is_valid_and_contains_its_day() {
        let harvest = Harvest::new(
            Uuid::now_v7(),
            "Dia",
            Crop::Corn,
            date("2026-01-01"),
            date("2026-01-01"),
        )
        .unwrap();

        assert!(harvest.contains(date("2026-01-01")));
        assert!(!harvest.contains(date("2026-01-02")));
    }

    #[test]
    fn overlaps_only_with_the_same_crop_and_shared_days() {
        let company_id = Uuid::now_v7();
        let first = soybean_2025(company_id);
        let touching = Harvest::new(
            company_id,
            "Soja safrinha",
            Crop::Soybean,
            date("2026-04-30"),
            date("2026-08-31"),
        )
        .unwrap();
        let after = Harvest::new(
            company_id,
            "Soja 2026",
            Crop::Soybean,
            date("2026-05-01"),
            date("2026-08-31"),
        )
        .unwrap();
        let corn = Harvest::new(
            company_id,
            "Milho",
            Crop::Corn,
            date("2025-10-01"),
            date("2026-02-01"),
        )
        .unwrap();

        assert!(first.overlaps(&touching));
        assert!(!first.overlaps(&after));
        assert!(!first.overlaps(&corn));
        assert!(!first.overlaps(&first));
    }

    #[test]
    fn update_keeps_the_crop_and_checks_the_period() {
        let mut harvest = soybean_2025(Uuid::now_v7());

        harvest
            .update("Soja 25/26", date("2025-08-01"), date("2026-05-31"))
            .unwrap();

        assert_eq!(harvest.name(), "Soja 25/26");
        assert_eq!(harvest.crop(), Crop::Soybean);
        assert!(
            harvest
                .update("Soja", date("2026-01-02"), date("2026-01-01"))
                .is_err()
        );
    }
}
