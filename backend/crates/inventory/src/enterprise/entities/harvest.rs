use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::text::harvest_text;
use uuid::Uuid;

use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::harvest_season::HarvestSeason;
use crate::enterprise::value_objects::text::NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harvest {
    id: Uuid,
    company_id: Uuid,
    name: String,
    crop: Crop,
    season: Option<HarvestSeason>,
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
    pub season: Option<HarvestSeason>,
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
            season: None,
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
            season: record.season,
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

    pub fn season(&self) -> Option<HarvestSeason> {
        self.season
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
            && self.season == other.season
            && !self.is_removed()
            && !other.is_removed()
            && self.starts_on <= other.ends_on
            && other.starts_on <= self.ends_on
    }

    /// Whether a harvest of another company is the same safra: same crop, dates that overlap, and
    /// the same season when both have one.
    pub fn matches_in_another_company(&self, other: &Harvest) -> bool {
        self.crop == other.crop
            && self.starts_on <= other.ends_on
            && other.starts_on <= self.ends_on
            && match (self.season, other.season) {
                (Some(season), Some(other)) => season == other,
                _ => true,
            }
    }

    pub fn overlap_error(&self) -> DomainError {
        DomainError::Rule {
            code: "harvest_overlap",
            message: format!(
                "O período se sobrepõe ao da {}, da mesma cultura e do mesmo tipo.",
                harvest_text(&self.name)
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

    pub fn change_season(&mut self, season: Option<HarvestSeason>) {
        self.season = season;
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
    fn a_harvest_of_another_company_matches_by_crop_dates_and_season_when_both_have_one() {
        let farm = harvest(Uuid::now_v7(), Crop::Corn, "2026-01-01", "2026-06-30");
        let merchant = Uuid::now_v7();
        let touching = harvest(merchant, Crop::Corn, "2026-06-30", "2026-12-31");
        let after = harvest(merchant, Crop::Corn, "2026-07-01", "2026-12-31");
        let soybean = harvest(merchant, Crop::Soybean, "2026-01-01", "2026-06-30");
        let with = |record: &Harvest, season| {
            let mut record = record.clone();
            record.change_season(Some(season));
            record
        };
        let second = with(&farm, HarvestSeason::Second);

        assert!(farm.matches_in_another_company(&touching));
        assert!(!farm.matches_in_another_company(&after));
        assert!(!farm.matches_in_another_company(&soybean));
        assert!(second.matches_in_another_company(&touching));
        assert!(farm.matches_in_another_company(&with(&touching, HarvestSeason::First)));
        assert!(second.matches_in_another_company(&with(&touching, HarvestSeason::Second)));
        assert!(!second.matches_in_another_company(&with(&touching, HarvestSeason::First)));
    }

    #[test]
    fn a_harvest_named_safra_is_named_once_in_the_overlap() {
        let mut harvest = harvest(Uuid::now_v7(), Crop::Soybean, "2025-09-01", "2026-04-30");
        harvest.rename("Safra 25/26").unwrap();

        assert_eq!(
            harvest.overlap_error().to_string(),
            "O período se sobrepõe ao da Safra 25/26, da mesma cultura e do mesmo tipo."
        );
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
    fn harvests_of_the_same_crop_and_different_types_may_overlap_and_no_type_is_a_type_of_its_own()
    {
        let company_id = Uuid::now_v7();
        let mut summer = harvest(company_id, Crop::Corn, "2025-09-01", "2026-07-31");
        summer.change_season(Some(HarvestSeason::First));
        let mut second = harvest(company_id, Crop::Corn, "2026-01-01", "2026-08-31");
        second.change_season(Some(HarvestSeason::Second));
        let mut another_second = harvest(company_id, Crop::Corn, "2026-03-01", "2026-09-30");
        another_second.change_season(Some(HarvestSeason::Second));
        let untyped = harvest(company_id, Crop::Corn, "2026-01-01", "2026-08-31");
        let another_untyped = harvest(company_id, Crop::Corn, "2026-02-01", "2026-03-31");

        assert!(!summer.overlaps(&second));
        assert!(second.overlaps(&another_second));
        assert!(!untyped.overlaps(&second));
        assert!(untyped.overlaps(&another_untyped));
    }

    #[test]
    fn a_new_harvest_has_no_type() {
        assert_eq!(
            harvest(Uuid::now_v7(), Crop::Corn, "2025-09-01", "2026-07-31").season(),
            None
        );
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
