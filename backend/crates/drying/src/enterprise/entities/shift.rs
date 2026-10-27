use std::ops::RangeInclusive;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::shift_period::ShiftPeriod;
use crate::enterprise::value_objects::text::{HELPER_NAME, NOTES};

const SLOT_SECONDS: i64 = 30 * 60;
const MOISTURE: &str = "Informe a umidade entre 0 e 100, com até uma casa decimal.";
const TEMPERATURE: &str = "Informe a temperatura em °C, com até uma casa decimal.";
const TEMPERATURE_FIELDS: [&str; 3] = ["temperatures.0", "temperatures.1", "temperatures.2"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadingValues {
    pub moisture_in: Option<Decimal>,
    pub moisture_out: Option<Decimal>,
    pub temperatures: [Option<Decimal>; 3],
    pub silo_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    id: Uuid,
    read_at: DateTime<Utc>,
    values: ReadingValues,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shift {
    id: Uuid,
    company_id: Uuid,
    dryer_id: Uuid,
    date: NaiveDate,
    period: ShiftPeriod,
    operator_user_id: Uuid,
    helper_name: Option<String>,
    product_id: Option<Uuid>,
    notes: Option<String>,
    readings: Vec<Reading>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct ShiftRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub dryer_id: Uuid,
    pub date: NaiveDate,
    pub period: ShiftPeriod,
    pub operator_user_id: Uuid,
    pub helper_name: Option<String>,
    pub product_id: Option<Uuid>,
    pub notes: Option<String>,
    pub readings: Vec<Reading>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub struct OpenShift<'a> {
    pub dryer_id: Uuid,
    pub date: NaiveDate,
    pub period: ShiftPeriod,
    pub operator_user_id: Uuid,
    pub helper_name: Option<&'a str>,
    pub product_id: Option<Uuid>,
    pub notes: Option<&'a str>,
}

fn invalid(field: &'static str, message: impl Into<String>) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.into(),
    }
}

fn measure(
    value: Option<Decimal>,
    range: RangeInclusive<Decimal>,
    field: &'static str,
    message: &str,
) -> Result<Option<Decimal>, DomainError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.normalize();
    if value.scale() > 1 || !range.contains(&value) {
        return Err(invalid(field, message));
    }
    Ok(Some(value))
}

fn clock_time(at: DateTime<Utc>) -> String {
    at.with_timezone(&Sao_Paulo).format("%H:%M").to_string()
}

fn next_slot(now: DateTime<Utc>) -> DateTime<Utc> {
    let seconds = now.timestamp();
    let past = seconds.rem_euclid(SLOT_SECONDS);
    let on_slot = past == 0 && now.timestamp_subsec_nanos() == 0;
    let slot = seconds - past + if on_slot { 0 } else { SLOT_SECONDS };
    DateTime::from_timestamp(slot, 0).unwrap_or(now)
}

fn average(values: impl Iterator<Item = Decimal>) -> Option<Decimal> {
    let (sum, count) = values.fold((Decimal::ZERO, 0u32), |(sum, count), value| {
        (sum + value, count + 1)
    });
    (count > 0).then(|| {
        (sum / Decimal::from(count))
            .round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero)
            .normalize()
    })
}

impl ReadingValues {
    fn validated(&self) -> Result<Self, DomainError> {
        let moisture = Decimal::ZERO..=Decimal::ONE_HUNDRED;
        let temperature = Decimal::from(-50)..=Decimal::from(300);
        let mut temperatures = [None; 3];
        for (index, value) in self.temperatures.iter().enumerate() {
            temperatures[index] = measure(
                *value,
                temperature.clone(),
                TEMPERATURE_FIELDS[index],
                TEMPERATURE,
            )?;
        }
        let values = Self {
            moisture_in: measure(self.moisture_in, moisture.clone(), "moisture_in", MOISTURE)?,
            moisture_out: measure(self.moisture_out, moisture, "moisture_out", MOISTURE)?,
            temperatures,
            silo_id: self.silo_id,
        };
        if values == Self::default() {
            return Err(invalid(
                "moisture_in",
                "Informe ao menos um valor da leitura.",
            ));
        }
        Ok(values)
    }
}

impl Reading {
    pub fn restore(id: Uuid, read_at: DateTime<Utc>, values: ReadingValues) -> Self {
        Self {
            id,
            read_at,
            values,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn read_at(&self) -> DateTime<Utc> {
        self.read_at
    }

    pub fn values(&self) -> &ReadingValues {
        &self.values
    }
}

impl Shift {
    pub fn open(
        company_id: Uuid,
        input: OpenShift<'_>,
        today: NaiveDate,
    ) -> Result<Self, DomainError> {
        if input.date > today {
            return Err(invalid("date", "A data não pode ser no futuro."));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            dryer_id: input.dryer_id,
            date: input.date,
            period: input.period,
            operator_user_id: input.operator_user_id,
            helper_name: HELPER_NAME.optional(input.helper_name)?,
            product_id: input.product_id,
            notes: NOTES.optional(input.notes)?,
            readings: Vec::new(),
            version: 1,
            created_at: shared_kernel::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: ShiftRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            dryer_id: record.dryer_id,
            date: record.date,
            period: record.period,
            operator_user_id: record.operator_user_id,
            helper_name: record.helper_name,
            product_id: record.product_id,
            notes: record.notes,
            readings: record.readings,
            version: record.version,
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

    pub fn dryer_id(&self) -> Uuid {
        self.dryer_id
    }

    pub fn date(&self) -> NaiveDate {
        self.date
    }

    pub fn period(&self) -> ShiftPeriod {
        self.period
    }

    pub fn operator_user_id(&self) -> Uuid {
        self.operator_user_id
    }

    pub fn helper_name(&self) -> Option<&str> {
        self.helper_name.as_deref()
    }

    pub fn product_id(&self) -> Option<Uuid> {
        self.product_id
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn readings(&self) -> &[Reading] {
        &self.readings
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

    pub fn starts_at(&self) -> DateTime<Utc> {
        self.period.starts_at(self.date)
    }

    pub fn ends_at(&self) -> DateTime<Utc> {
        self.period.ends_at(self.date)
    }

    pub fn set_operator(&mut self, user_id: Uuid) {
        self.operator_user_id = user_id;
    }

    pub fn set_helper_name(&mut self, name: Option<&str>) -> Result<(), DomainError> {
        self.helper_name = HELPER_NAME.optional(name)?;
        Ok(())
    }

    pub fn set_product(&mut self, product_id: Option<Uuid>) {
        self.product_id = product_id;
    }

    pub fn set_notes(&mut self, notes: Option<&str>) -> Result<(), DomainError> {
        self.notes = NOTES.optional(notes)?;
        Ok(())
    }

    pub fn reading(
        &self,
        id: Uuid,
        read_at: DateTime<Utc>,
        values: &ReadingValues,
        now: DateTime<Utc>,
    ) -> Result<Reading, DomainError> {
        let (starts_at, ends_at) = (self.starts_at(), self.ends_at());
        if read_at < starts_at || read_at > ends_at {
            return Err(invalid(
                "read_at",
                format!(
                    "O horário está fora do turno: {} às {}.",
                    clock_time(starts_at),
                    clock_time(ends_at)
                ),
            ));
        }
        if (read_at - starts_at).num_seconds() % SLOT_SECONDS != 0
            || read_at.timestamp_subsec_nanos() != 0
        {
            return Err(invalid(
                "read_at",
                "Escolha um horário da grade: na hora cheia ou na meia hora.",
            ));
        }
        let limit = next_slot(now);
        if read_at > limit {
            return Err(invalid(
                "read_at",
                format!(
                    "O horário ainda não chegou: registre até as {}.",
                    clock_time(limit)
                ),
            ));
        }
        Ok(Reading {
            id,
            read_at,
            values: values.validated()?,
        })
    }

    pub fn slot_taken(&self, read_at: DateTime<Utc>, except: Option<Uuid>) -> bool {
        self.readings
            .iter()
            .any(|reading| reading.read_at == read_at && Some(reading.id) != except)
    }

    pub fn find_reading(&self, id: Uuid) -> Option<&Reading> {
        self.readings.iter().find(|reading| reading.id == id)
    }

    pub fn put_reading(&mut self, reading: Reading) {
        self.readings.retain(|existing| existing.id != reading.id);
        self.readings.push(reading);
        self.readings.sort_by_key(|reading| reading.read_at);
    }

    pub fn take_reading(&mut self, id: Uuid) -> Option<Reading> {
        let index = self.readings.iter().position(|reading| reading.id == id)?;
        Some(self.readings.remove(index))
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at.get_or_insert(at);
    }

    pub fn bump_version(&mut self) {
        self.version += 1;
    }

    pub fn avg_moisture_in(&self) -> Option<Decimal> {
        average(self.readings.iter().filter_map(|r| r.values.moisture_in))
    }

    pub fn avg_moisture_out(&self) -> Option<Decimal> {
        average(self.readings.iter().filter_map(|r| r.values.moisture_out))
    }

    pub fn points_removed(&self) -> Option<Decimal> {
        Some((self.avg_moisture_in()? - self.avg_moisture_out()?).normalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn decimal(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    fn shift(period: ShiftPeriod) -> Shift {
        Shift::open(
            Uuid::now_v7(),
            OpenShift {
                dryer_id: Uuid::now_v7(),
                date: "2026-03-15".parse().unwrap(),
                period,
                operator_user_id: Uuid::now_v7(),
                helper_name: Some(" João "),
                product_id: None,
                notes: None,
            },
            "2026-03-15".parse().unwrap(),
        )
        .unwrap()
    }

    fn values() -> ReadingValues {
        ReadingValues {
            moisture_in: Some(decimal("18.5")),
            moisture_out: Some(decimal("13.5")),
            temperatures: [
                Some(decimal("85.0")),
                Some(decimal("42")),
                Some(decimal("38")),
            ],
            silo_id: Some(Uuid::now_v7()),
        }
    }

    fn message(result: Result<Reading, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    const LATER: &str = "2026-04-01T12:00:00Z";

    #[test]
    fn opens_the_day_shift_from_seven_to_nineteen_with_the_helper_trimmed() {
        let shift = shift(ShiftPeriod::Day);

        assert_eq!(shift.starts_at(), at("2026-03-15T07:00:00-03:00"));
        assert_eq!(shift.ends_at(), at("2026-03-15T19:00:00-03:00"));
        assert_eq!(shift.helper_name(), Some("João"));
        assert_eq!(shift.version(), 1);
        assert_eq!(shift.avg_moisture_in(), None);
        assert_eq!(shift.points_removed(), None);
    }

    #[test]
    fn a_shift_date_in_the_future_is_invalid() {
        let result = Shift::open(
            Uuid::now_v7(),
            OpenShift {
                dryer_id: Uuid::now_v7(),
                date: "2026-03-16".parse().unwrap(),
                period: ShiftPeriod::Day,
                operator_user_id: Uuid::now_v7(),
                helper_name: None,
                product_id: None,
                notes: None,
            },
            "2026-03-15".parse().unwrap(),
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid { field: "date", message }) if message == "A data não pode ser no futuro."
        ));
    }

    #[test]
    fn keeps_a_reading_on_its_slot_with_the_values_normalized() {
        let mut shift = shift(ShiftPeriod::Day);

        let reading = shift
            .reading(
                Uuid::now_v7(),
                at("2026-03-15T07:30:00-03:00"),
                &values(),
                at(LATER),
            )
            .unwrap();
        shift.put_reading(reading);

        let kept = &shift.readings()[0];
        assert_eq!(kept.read_at(), at("2026-03-15T10:30:00Z"));
        assert_eq!(kept.values().temperatures[0].unwrap().to_string(), "85");
        assert!(shift.slot_taken(at("2026-03-15T07:30:00-03:00"), None));
        assert!(!shift.slot_taken(at("2026-03-15T07:30:00-03:00"), Some(kept.id())));
    }

    #[test]
    fn the_night_grid_runs_from_nineteen_to_seven_both_ends_included() {
        let shift = shift(ShiftPeriod::Night);
        let reading = |time: &str| shift.reading(Uuid::now_v7(), at(time), &values(), at(LATER));

        assert!(reading("2026-03-15T19:00:00-03:00").is_ok());
        assert!(reading("2026-03-16T07:00:00-03:00").is_ok());
        assert_eq!(
            message(reading("2026-03-16T07:30:00-03:00")),
            (
                "read_at",
                "O horário está fora do turno: 19:00 às 07:00.".to_string()
            )
        );
        assert_eq!(
            message(reading("2026-03-15T18:30:00-03:00")).1,
            "O horário está fora do turno: 19:00 às 07:00."
        );
        assert_eq!(
            message(reading("2026-03-15T19:40:00-03:00")).1,
            "Escolha um horário da grade: na hora cheia ou na meia hora."
        );
        assert_eq!(
            message(reading("2026-03-15T19:30:01-03:00")).1,
            "Escolha um horário da grade: na hora cheia ou na meia hora."
        );
    }

    #[test]
    fn a_reading_may_take_the_next_slot_early_but_not_one_beyond() {
        let shift = shift(ShiftPeriod::Day);
        let now = at("2026-03-15T07:48:00-03:00");
        let reading = |time: &str| shift.reading(Uuid::now_v7(), at(time), &values(), now);

        assert!(reading("2026-03-15T08:00:00-03:00").is_ok());
        assert_eq!(
            message(reading("2026-03-15T08:30:00-03:00")),
            (
                "read_at",
                "O horário ainda não chegou: registre até as 08:00.".to_string()
            )
        );
        assert!(
            shift
                .reading(
                    Uuid::now_v7(),
                    at("2026-03-15T08:00:00-03:00"),
                    &values(),
                    at("2026-03-15T08:00:00-03:00")
                )
                .is_ok()
        );
        assert!(
            shift
                .reading(
                    Uuid::now_v7(),
                    at("2026-03-15T08:30:00-03:00"),
                    &values(),
                    at("2026-03-15T08:00:00-03:00")
                )
                .is_err()
        );
    }

    #[test]
    fn refuses_a_moisture_or_temperature_out_of_range_or_with_two_decimals() {
        let shift = shift(ShiftPeriod::Day);
        let check = |values: ReadingValues| {
            message(shift.reading(
                Uuid::now_v7(),
                at("2026-03-15T07:00:00-03:00"),
                &values,
                at(LATER),
            ))
        };
        let moisture = "Informe a umidade entre 0 e 100, com até uma casa decimal.".to_string();
        let temperature = "Informe a temperatura em °C, com até uma casa decimal.".to_string();

        for (values, expected) in [
            (
                ReadingValues {
                    moisture_in: Some(decimal("100.1")),
                    ..values()
                },
                ("moisture_in", moisture.clone()),
            ),
            (
                ReadingValues {
                    moisture_out: Some(decimal("13.55")),
                    ..values()
                },
                ("moisture_out", moisture.clone()),
            ),
            (
                ReadingValues {
                    moisture_out: Some(decimal("-0.1")),
                    ..values()
                },
                ("moisture_out", moisture),
            ),
            (
                ReadingValues {
                    temperatures: [None, Some(decimal("300.1")), None],
                    ..values()
                },
                ("temperatures.1", temperature.clone()),
            ),
            (
                ReadingValues {
                    temperatures: [None, None, Some(decimal("-50.5"))],
                    ..values()
                },
                ("temperatures.2", temperature.clone()),
            ),
            (
                ReadingValues {
                    temperatures: [Some(decimal("85.25")), None, None],
                    ..values()
                },
                ("temperatures.0", temperature),
            ),
            (
                ReadingValues::default(),
                (
                    "moisture_in",
                    "Informe ao menos um valor da leitura.".to_string(),
                ),
            ),
        ] {
            assert_eq!(check(values), expected);
        }
        assert!(
            shift
                .reading(
                    Uuid::now_v7(),
                    at("2026-03-15T07:00:00-03:00"),
                    &ReadingValues {
                        moisture_in: Some(decimal("13.50")),
                        moisture_out: Some(decimal("100")),
                        temperatures: [Some(decimal("-50")), Some(decimal("300")), None],
                        silo_id: None,
                    },
                    at(LATER),
                )
                .is_ok()
        );
    }

    #[test]
    fn averages_the_readings_that_have_each_moisture_half_up() {
        let mut shift = shift(ShiftPeriod::Day);
        for (time, moisture_in, moisture_out) in [
            ("2026-03-15T08:00:00-03:00", Some("18.5"), Some("13.5")),
            ("2026-03-15T07:00:00-03:00", Some("18.6"), Some("13.4")),
            ("2026-03-15T07:30:00-03:00", None, Some("13.4")),
        ] {
            let reading = shift
                .reading(
                    Uuid::now_v7(),
                    at(time),
                    &ReadingValues {
                        moisture_in: moisture_in.map(decimal),
                        moisture_out: moisture_out.map(decimal),
                        ..ReadingValues::default()
                    },
                    at(LATER),
                )
                .unwrap();
            shift.put_reading(reading);
        }

        assert_eq!(shift.avg_moisture_in(), Some(decimal("18.6")));
        assert_eq!(shift.avg_moisture_out(), Some(decimal("13.4")));
        assert_eq!(shift.points_removed(), Some(decimal("5.2")));
        let times: Vec<_> = shift.readings().iter().map(Reading::read_at).collect();
        assert!(times.is_sorted());
    }

    #[test]
    fn the_night_shift_takes_the_next_slot_across_midnight_in_brasilia_time() {
        let shift = shift(ShiftPeriod::Night);
        let now = at("2026-03-16T00:10:00-03:00");
        let reading = |time: &str| shift.reading(Uuid::now_v7(), at(time), &values(), now);

        assert!(reading("2026-03-15T23:30:00-03:00").is_ok());
        assert!(reading("2026-03-16T00:30:00-03:00").is_ok());
        assert_eq!(
            message(reading("2026-03-16T01:00:00-03:00")),
            (
                "read_at",
                "O horário ainda não chegou: registre até as 00:30.".to_string()
            )
        );
        let before_start = |time: &str| {
            shift.reading(
                Uuid::now_v7(),
                at(time),
                &values(),
                at("2026-03-15T18:40:00-03:00"),
            )
        };
        assert!(before_start("2026-03-15T19:00:00-03:00").is_ok());
        assert_eq!(
            message(before_start("2026-03-15T19:30:00-03:00")).1,
            "O horário ainda não chegou: registre até as 19:00."
        );
    }

    #[test]
    fn an_average_exactly_on_the_half_rounds_up_not_to_even() {
        let mut shift = shift(ShiftPeriod::Day);
        for (time, moisture_in, moisture_out) in [
            ("2026-03-15T07:00:00-03:00", "18.0", "13.2"),
            ("2026-03-15T07:30:00-03:00", "18.1", "13.3"),
        ] {
            let reading = shift
                .reading(
                    Uuid::now_v7(),
                    at(time),
                    &ReadingValues {
                        moisture_in: Some(decimal(moisture_in)),
                        moisture_out: Some(decimal(moisture_out)),
                        ..ReadingValues::default()
                    },
                    at(LATER),
                )
                .unwrap();
            shift.put_reading(reading);
        }

        assert_eq!(shift.avg_moisture_in(), Some(decimal("18.1")));
        assert_eq!(shift.avg_moisture_out(), Some(decimal("13.3")));
        assert_eq!(shift.points_removed().unwrap().to_string(), "4.8");
    }

    #[test]
    fn a_reading_moves_and_leaves_its_slot_empty() {
        let mut shift = shift(ShiftPeriod::Day);
        let first = shift
            .reading(
                Uuid::now_v7(),
                at("2026-03-15T07:30:00-03:00"),
                &values(),
                at(LATER),
            )
            .unwrap();
        let id = first.id();
        shift.put_reading(first);

        let moved = shift
            .reading(id, at("2026-03-15T09:00:00-03:00"), &values(), at(LATER))
            .unwrap();
        shift.put_reading(moved);

        assert_eq!(shift.readings().len(), 1);
        assert!(!shift.slot_taken(at("2026-03-15T07:30:00-03:00"), None));
        assert!(shift.take_reading(id).is_some());
        assert!(shift.readings().is_empty());
    }
}
