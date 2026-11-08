use chrono::{DateTime, Days, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::people::PeopleRules;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::text::{SECTOR_NAME, WHAT_TO_LOOK_AT};

const FREQUENCY_MESSAGE: &str = "Informe de quantos em quantos dias o setor é vistoriado.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sector {
    id: Uuid,
    company_id: Uuid,
    area_id: Uuid,
    name: String,
    caretakers: Vec<PersonRef>,
    what_to_look_at: Option<String>,
    frequency_days: i32,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct NewSector<'a> {
    pub company_id: Uuid,
    pub area_id: Uuid,
    pub name: &'a str,
    pub rules: &'a PeopleRules,
    pub caretakers: &'a [PersonRef],
    pub what_to_look_at: Option<&'a str>,
    pub frequency_days: Option<i32>,
}

pub struct SectorRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub area_id: Uuid,
    pub name: String,
    pub caretakers: Vec<PersonRef>,
    pub what_to_look_at: Option<String>,
    pub frequency_days: i32,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn frequency(days: Option<i32>) -> Result<i32, DomainError> {
    days.filter(|days| (1..=365).contains(days))
        .ok_or_else(|| DomainError::Invalid {
            field: "frequency_days",
            message: FREQUENCY_MESSAGE.to_string(),
        })
}

impl Sector {
    pub fn new(new: NewSector<'_>) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            area_id: new.area_id,
            name: SECTOR_NAME.required(new.name)?,
            caretakers: new.rules.check(new.caretakers)?,
            what_to_look_at: WHAT_TO_LOOK_AT.optional(new.what_to_look_at)?,
            frequency_days: frequency(new.frequency_days)?,
            version: 0,
            created_at: shared_kernel::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: SectorRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            area_id: record.area_id,
            name: SECTOR_NAME.required(&record.name)?,
            caretakers: record.caretakers,
            what_to_look_at: record.what_to_look_at,
            frequency_days: frequency(Some(record.frequency_days))?,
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

    pub fn area_id(&self) -> Uuid {
        self.area_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The stored references, in order; read normalization is the caller's (`Labels`).
    pub fn caretakers(&self) -> &[PersonRef] {
        &self.caretakers
    }

    pub fn what_to_look_at(&self) -> Option<&str> {
        self.what_to_look_at.as_deref()
    }

    pub fn frequency_days(&self) -> i32 {
        self.frequency_days
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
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

    pub fn move_to(&mut self, area_id: Uuid) {
        self.area_id = area_id;
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = SECTOR_NAME.required(name)?;
        Ok(())
    }

    pub fn set_caretakers(
        &mut self,
        rules: &PeopleRules,
        caretakers: &[PersonRef],
    ) -> Result<(), DomainError> {
        self.caretakers = rules.check(caretakers)?;
        Ok(())
    }

    pub fn set_what_to_look_at(&mut self, text: Option<&str>) -> Result<(), DomainError> {
        self.what_to_look_at = WHAT_TO_LOOK_AT.optional(text)?;
        Ok(())
    }

    pub fn set_frequency_days(&mut self, days: i32) -> Result<(), DomainError> {
        self.frequency_days = frequency(Some(days))?;
        Ok(())
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at.get_or_insert(at);
    }

    pub fn not_visited_on(&self, day: NaiveDate, last_observed: Option<NaiveDate>) -> bool {
        if self.is_removed() || brasilia_date(self.created_at) > day {
            return false;
        }
        let window = u64::try_from(self.frequency_days - 1).unwrap_or(0);
        let first_day = day.checked_sub_days(Days::new(window)).unwrap_or(day);
        last_observed.is_none_or(|last| last < first_day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::people::CARETAKERS;

    fn day(value: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, value).unwrap()
    }

    fn sector(frequency_days: i32) -> Sector {
        Sector::restore(SectorRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            area_id: Uuid::now_v7(),
            name: "Galinheiro".to_string(),
            caretakers: Vec::new(),
            what_to_look_at: None,
            frequency_days,
            version: 0,
            created_at: DateTime::parse_from_rfc3339("2026-10-01T12:00:00-03:00")
                .unwrap()
                .to_utc(),
            deleted_at: None,
        })
        .unwrap()
    }

    fn new_sector<'a>(caretakers: &'a [PersonRef], frequency_days: Option<i32>) -> NewSector<'a> {
        NewSector {
            company_id: Uuid::now_v7(),
            area_id: Uuid::now_v7(),
            name: " Barracão ",
            rules: &CARETAKERS,
            caretakers,
            what_to_look_at: Some(" Telhado, goteiras\nsacos de adubo "),
            frequency_days,
        }
    }

    #[test]
    fn new_trims_its_texts_and_keeps_its_caretakers() {
        let joao = PersonRef::Member(Uuid::now_v7());
        let luiz = PersonRef::Employee(Uuid::now_v7());

        let sector = Sector::new(new_sector(&[joao, luiz, joao], Some(7))).unwrap();

        assert_eq!(sector.name(), "Barracão");
        assert_eq!(
            sector.what_to_look_at(),
            Some("Telhado, goteiras\nsacos de adubo")
        );
        assert_eq!(sector.caretakers(), [joao, luiz]);
        assert_eq!(sector.frequency_days(), 7);
    }

    #[test]
    fn a_fourth_caretaker_is_invalid() {
        let four: Vec<PersonRef> = (0..4)
            .map(|_| PersonRef::Employee(Uuid::now_v7()))
            .collect();

        assert!(matches!(
            Sector::new(new_sector(&four, Some(1))),
            Err(DomainError::Invalid { field: "caretakers", message })
                if message == "Escolha no máximo 3 responsáveis pelo setor."
        ));
    }

    #[test]
    fn the_frequency_goes_from_1_to_365_days() {
        for days in [None, Some(0), Some(366), Some(-1)] {
            assert!(matches!(
                Sector::new(new_sector(&[], days)),
                Err(DomainError::Invalid { field: "frequency_days", message }) if message == FREQUENCY_MESSAGE
            ));
        }
        assert!(Sector::new(new_sector(&[], Some(1))).is_ok());
        assert!(Sector::new(new_sector(&[], Some(365))).is_ok());
    }

    #[test]
    fn a_daily_sector_without_an_observation_that_day_is_not_visited() {
        let galinheiro = sector(1);

        assert!(galinheiro.not_visited_on(day(17), None));
        assert!(galinheiro.not_visited_on(day(17), Some(day(16))));
        assert!(!galinheiro.not_visited_on(day(17), Some(day(17))));
    }

    #[test]
    fn a_weekly_sector_last_seen_on_the_14th_is_due_again_on_the_21st() {
        let oficina = sector(7);

        assert!(!oficina.not_visited_on(day(17), Some(day(14))));
        assert!(!oficina.not_visited_on(day(20), Some(day(14))));
        assert!(oficina.not_visited_on(day(21), Some(day(14))));
    }

    fn sector_created_at(frequency_days: i32, created_at: &str) -> Sector {
        Sector::restore(SectorRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            area_id: Uuid::now_v7(),
            name: "Galinheiro".to_string(),
            caretakers: Vec::new(),
            what_to_look_at: None,
            frequency_days,
            version: 0,
            created_at: DateTime::parse_from_rfc3339(created_at).unwrap().to_utc(),
            deleted_at: None,
        })
        .unwrap()
    }

    #[test]
    fn the_window_is_the_frequency_counted_back_from_the_day_inclusive() {
        let every_two = sector(2);
        let every_year = sector(365);
        let december_31 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();

        assert!(!every_two.not_visited_on(day(17), Some(day(16))));
        assert!(every_two.not_visited_on(day(17), Some(day(15))));
        assert!(!every_year.not_visited_on(december_31, Some(december_31 - Days::new(364))));
        assert!(every_year.not_visited_on(december_31, Some(december_31 - Days::new(365))));
    }

    #[test]
    fn a_sector_registered_at_22_30_in_brasilia_counts_from_that_brasilia_day() {
        let late_evening = sector_created_at(1, "2026-10-18T01:30:00Z");

        assert!(late_evening.not_visited_on(day(17), None));
        assert!(!late_evening.not_visited_on(day(16), None));
    }

    #[test]
    fn a_sector_registered_in_the_first_minutes_of_the_brasilia_day_counts_from_it() {
        let after_midnight = sector_created_at(1, "2026-10-17T03:05:00Z");

        assert!(after_midnight.not_visited_on(day(17), None));
        assert!(!after_midnight.not_visited_on(day(16), None));
    }

    #[test]
    fn a_removed_sector_or_one_registered_later_is_never_not_visited() {
        let mut removed = sector(1);
        removed.remove(Utc::now());

        assert!(!removed.not_visited_on(day(17), None));
        assert!(!sector(1).not_visited_on(day(1) - Days::new(1), None));
        assert!(sector(1).not_visited_on(day(1), None));
    }
}
