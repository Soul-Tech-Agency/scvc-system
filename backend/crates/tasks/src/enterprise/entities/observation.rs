use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::text::{OBSERVATION_TEXT, POINT};

pub const FUTURE_DATE: &str = "A data não pode ser no futuro.";
const SECTOR_REQUIRED: &str = "Escolha o setor.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    id: Uuid,
    company_id: Uuid,
    date: NaiveDate,
    record_of: RecordOf,
    sector_id: Option<Uuid>,
    point: Option<String>,
    text: String,
    situation: ObservationSituation,
    author_id: Uuid,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct NewObservation<'a> {
    pub company_id: Uuid,
    pub date: Option<NaiveDate>,
    pub record_of: RecordOf,
    pub sector_id: Option<Uuid>,
    pub point: Option<&'a str>,
    pub text: &'a str,
    pub situation: ObservationSituation,
    pub author_id: Uuid,
}

pub struct ObservationRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub date: NaiveDate,
    pub record_of: RecordOf,
    pub sector_id: Option<Uuid>,
    pub point: Option<String>,
    pub text: String,
    pub situation: ObservationSituation,
    pub author_id: Uuid,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn checked_date(date: NaiveDate, today: NaiveDate) -> Result<NaiveDate, DomainError> {
    if date > today {
        return Err(invalid("date", FUTURE_DATE));
    }
    Ok(date)
}

fn checked_sector(
    record_of: RecordOf,
    sector_id: Option<Uuid>,
) -> Result<Option<Uuid>, DomainError> {
    if sector_id.is_none() && record_of.task_id().is_none() {
        return Err(invalid("sector_id", SECTOR_REQUIRED));
    }
    Ok(sector_id)
}

impl Observation {
    pub fn new(new: NewObservation<'_>, today: NaiveDate) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            date: checked_date(new.date.unwrap_or(today), today)?,
            record_of: new.record_of,
            sector_id: checked_sector(new.record_of, new.sector_id)?,
            point: POINT.optional(new.point)?,
            text: OBSERVATION_TEXT.required(new.text)?,
            situation: new.situation,
            author_id: new.author_id,
            version: 0,
            created_at: shared_kernel::now(),
        })
    }

    pub fn restore(record: ObservationRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            date: record.date,
            record_of: record.record_of,
            sector_id: checked_sector(record.record_of, record.sector_id)?,
            point: record.point,
            text: record.text,
            situation: record.situation,
            author_id: record.author_id,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn date(&self) -> NaiveDate {
        self.date
    }

    pub fn record_of(&self) -> RecordOf {
        self.record_of
    }

    pub fn sector_id(&self) -> Option<Uuid> {
        self.sector_id
    }

    pub fn point(&self) -> Option<&str> {
        self.point.as_deref()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn situation(&self) -> ObservationSituation {
        self.situation
    }

    pub fn author_id(&self) -> Uuid {
        self.author_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }

    pub fn set_date(&mut self, date: NaiveDate, today: NaiveDate) -> Result<(), DomainError> {
        self.date = checked_date(date, today)?;
        Ok(())
    }

    pub fn set_sector(&mut self, sector_id: Option<Uuid>) -> Result<(), DomainError> {
        self.sector_id = checked_sector(self.record_of, sector_id)?;
        Ok(())
    }

    pub fn set_point(&mut self, point: Option<&str>) -> Result<(), DomainError> {
        self.point = POINT.optional(point)?;
        Ok(())
    }

    pub fn set_text(&mut self, text: &str) -> Result<(), DomainError> {
        self.text = OBSERVATION_TEXT.required(text)?;
        Ok(())
    }

    pub fn set_situation(&mut self, situation: ObservationSituation) {
        self.situation = situation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(value: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, value).unwrap()
    }

    fn new<'a>(
        date: Option<NaiveDate>,
        sector_id: Option<Uuid>,
        text: &'a str,
    ) -> NewObservation<'a> {
        NewObservation {
            company_id: Uuid::now_v7(),
            date,
            record_of: RecordOf::Inspection,
            sector_id,
            point: Some(" telhado "),
            text,
            situation: ObservationSituation::Moderate,
            author_id: Uuid::now_v7(),
        }
    }

    fn invalid_of(result: Result<Observation, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn without_a_date_it_is_today_with_its_point_and_text_trimmed() {
        let observation = Observation::new(
            new(
                None,
                Some(Uuid::now_v7()),
                " Goteira sobre os sacos de adubo ",
            ),
            day(17),
        )
        .unwrap();

        assert_eq!(observation.date(), day(17));
        assert_eq!(observation.point(), Some("telhado"));
        assert_eq!(observation.text(), "Goteira sobre os sacos de adubo");
    }

    #[test]
    fn an_earlier_date_is_kept_and_a_future_one_is_invalid() {
        let sector = Some(Uuid::now_v7());

        assert_eq!(
            Observation::new(new(Some(day(15)), sector, "Visto"), day(17))
                .unwrap()
                .date(),
            day(15)
        );
        assert_eq!(
            invalid_of(Observation::new(
                new(Some(day(18)), sector, "Visto"),
                day(17)
            )),
            ("date", FUTURE_DATE.to_string())
        );
    }

    #[test]
    fn the_date_of_today_is_valid_and_the_next_day_is_not_even_by_one_day() {
        let sector = Some(Uuid::now_v7());

        assert!(Observation::new(new(Some(day(17)), sector, "Visto"), day(17)).is_ok());
        assert_eq!(
            invalid_of(Observation::new(
                new(Some(day(18)), sector, "Visto"),
                day(17)
            )),
            ("date", FUTURE_DATE.to_string())
        );
    }

    #[test]
    fn the_text_and_the_point_obey_their_limits() {
        let sector = Some(Uuid::now_v7());
        let long = "t".repeat(10_001);
        let at_the_limit = "t".repeat(2_000);

        assert_eq!(
            invalid_of(Observation::new(new(None, sector, &long), day(17))).0,
            "text"
        );
        assert!(Observation::new(new(None, sector, &at_the_limit), day(17)).is_ok());
        let long_point = "p".repeat(201);
        let mut with_point = new(None, sector, "Visto");
        with_point.point = Some(&long_point);
        assert_eq!(invalid_of(Observation::new(with_point, day(17))).0, "point");
        let mut blank_point = new(None, sector, "Visto");
        blank_point.point = Some("   ");
        assert_eq!(
            Observation::new(blank_point, day(17)).unwrap().point(),
            None
        );
    }

    #[test]
    fn the_text_is_required() {
        assert_eq!(
            invalid_of(Observation::new(
                new(None, Some(Uuid::now_v7()), " "),
                day(17)
            )),
            ("text", "Descreva o que foi visto.".to_string())
        );
    }

    #[test]
    fn an_inspection_and_a_run_need_a_sector_and_a_task_record_does_not() {
        for record_of in [RecordOf::Inspection, RecordOf::RoutineRun(Uuid::now_v7())] {
            let without_sector = NewObservation {
                record_of,
                ..new(None, None, "Visto")
            };
            assert_eq!(
                invalid_of(Observation::new(without_sector, day(17))),
                ("sector_id", SECTOR_REQUIRED.to_string())
            );
        }
        let on_task = NewObservation {
            record_of: RecordOf::Task(Uuid::now_v7()),
            ..new(None, None, "Feito")
        };
        assert!(Observation::new(on_task, day(17)).is_ok());
    }

    #[test]
    fn an_inspection_or_a_runs_observation_keeps_a_sector_when_edited() {
        let mut observation =
            Observation::new(new(None, Some(Uuid::now_v7()), "Visto"), day(17)).unwrap();
        let on_run = NewObservation {
            record_of: RecordOf::RoutineRun(Uuid::now_v7()),
            ..new(None, Some(Uuid::now_v7()), "Limpo")
        };

        assert!(observation.set_sector(None).is_err());
        assert!(
            Observation::new(on_run, day(17))
                .unwrap()
                .set_sector(None)
                .is_err()
        );
        assert!(observation.set_date(day(18), day(17)).is_err());
        assert!(observation.set_date(day(16), day(17)).is_ok());
    }
}
