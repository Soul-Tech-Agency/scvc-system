use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::text::NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harvest {
    id: Uuid,
    company_id: Uuid,
    name: String,
    crop: Crop,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct HarvestRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub crop: Crop,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check_period(starts_on: NaiveDate, ends_on: NaiveDate) -> Result<(), DomainError> {
    if ends_on < starts_on {
        return Err(DomainError::Invalid {
            field: "ends_on",
            message: "A data final não pode ser antes da inicial.".to_string(),
        });
    }
    Ok(())
}

impl Harvest {
    pub fn new(
        company_id: Uuid,
        name: &str,
        crop: Crop,
        starts_on: NaiveDate,
        ends_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        let name = NAME.required(name)?;
        check_period(starts_on, ends_on)?;

        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name,
            crop,
            starts_on,
            ends_on,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: HarvestRecord) -> Result<Self, DomainError> {
        let name = NAME.required(&record.name)?;
        check_period(record.starts_on, record.ends_on)?;

        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name,
            crop: record.crop,
            starts_on: record.starts_on,
            ends_on: record.ends_on,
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

    pub fn crop(&self) -> Crop {
        self.crop
    }

    pub fn starts_on(&self) -> NaiveDate {
        self.starts_on
    }

    pub fn ends_on(&self) -> NaiveDate {
        self.ends_on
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

    pub fn contains(&self, date: NaiveDate) -> bool {
        self.starts_on <= date && date <= self.ends_on
    }

    pub fn overlaps(&self, other: &Harvest) -> bool {
        self.id != other.id
            && self.company_id == other.company_id
            && self.crop == other.crop
            && !self.is_removed()
            && !other.is_removed()
            && self.starts_on <= other.ends_on
            && other.starts_on <= self.ends_on
    }

    pub fn overlap_error(&self) -> DomainError {
        DomainError::Rule {
            code: "harvest_overlap",
            message: format!(
                "O período se sobrepõe ao da safra {}, da mesma cultura.",
                self.name
            ),
        }
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = NAME.required(name)?;
        Ok(())
    }

    pub fn change_period(
        &mut self,
        starts_on: NaiveDate,
        ends_on: NaiveDate,
    ) -> Result<(), DomainError> {
        check_period(starts_on, ends_on)?;
        self.starts_on = starts_on;
        self.ends_on = ends_on;
        Ok(())
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn harvest(company_id: Uuid, crop: Crop, starts_on: &str, ends_on: &str) -> Harvest {
        Harvest::new(company_id, "Safra", crop, date(starts_on), date(ends_on)).unwrap()
    }

    #[test]
    fn the_end_may_be_the_start_but_not_before_it() {
        let company_id = Uuid::now_v7();

        assert!(
            Harvest::new(
                company_id,
                "Um dia",
                Crop::Corn,
                date("2025-02-01"),
                date("2025-02-01")
            )
            .is_ok()
        );
        assert!(matches!(
            Harvest::new(
                company_id,
                "Ao contrário",
                Crop::Corn,
                date("2025-02-02"),
                date("2025-02-01")
            ),
            Err(DomainError::Invalid {
                field: "ends_on",
                ..
            })
        ));
    }

    #[test]
    fn contains_both_ends_of_its_period() {
        let harvest = harvest(Uuid::now_v7(), Crop::Soybean, "2025-09-01", "2026-04-30");

        assert!(harvest.contains(date("2025-09-01")));
        assert!(harvest.contains(date("2026-04-30")));
        assert!(!harvest.contains(date("2025-08-31")));
        assert!(!harvest.contains(date("2026-05-01")));
    }

    #[test]
    fn harvests_of_the_same_crop_overlap_when_their_periods_touch() {
        let company_id = Uuid::now_v7();
        let first = harvest(company_id, Crop::Soybean, "2025-09-01", "2026-04-30");
        let touching = harvest(company_id, Crop::Soybean, "2026-04-30", "2026-08-31");
        let after = harvest(company_id, Crop::Soybean, "2026-05-01", "2026-08-31");

        assert!(first.overlaps(&touching));
        assert!(!first.overlaps(&after));
    }

    #[test]
    fn harvests_of_different_crops_or_companies_never_overlap() {
        let company_id = Uuid::now_v7();
        let soybean = harvest(company_id, Crop::Soybean, "2025-09-01", "2026-04-30");
        let corn = harvest(company_id, Crop::Corn, "2025-09-01", "2026-04-30");
        let elsewhere = harvest(Uuid::now_v7(), Crop::Soybean, "2025-09-01", "2026-04-30");

        assert!(!soybean.overlaps(&corn));
        assert!(!soybean.overlaps(&elsewhere));
        assert!(!soybean.overlaps(&soybean));
    }

    #[test]
    fn a_removed_harvest_overlaps_nothing() {
        let company_id = Uuid::now_v7();
        let first = harvest(company_id, Crop::Soybean, "2025-09-01", "2026-04-30");
        let mut removed = harvest(company_id, Crop::Soybean, "2025-09-01", "2026-04-30");
        removed.remove();

        assert!(!first.overlaps(&removed));
    }

    #[test]
    fn the_overlap_error_names_the_harvest_in_the_way() {
        let first = harvest(Uuid::now_v7(), Crop::Soybean, "2025-09-01", "2026-04-30");

        match first.overlap_error() {
            DomainError::Rule { code, message } => {
                assert_eq!(code, "harvest_overlap");
                assert!(message.contains("Safra"));
            }
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn change_period_keeps_the_rule_and_the_crop() {
        let mut harvest = harvest(Uuid::now_v7(), Crop::Soybean, "2025-09-01", "2026-04-30");

        assert!(
            harvest
                .change_period(date("2026-01-01"), date("2025-01-01"))
                .is_err()
        );
        harvest
            .change_period(date("2025-10-01"), date("2026-05-31"))
            .unwrap();

        assert_eq!(harvest.starts_on(), date("2025-10-01"));
        assert_eq!(harvest.crop(), Crop::Soybean);
    }
}
