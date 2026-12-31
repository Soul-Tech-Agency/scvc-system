use chrono::{DateTime, Datelike, NaiveDate, SubsecRound, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

const DAY_MINUTES: i32 = 24 * 60;

/// The minutes expected of a registered employee on each weekday, from `starts_on` until the
/// first day of his next schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkSchedule {
    company_id: Uuid,
    employee_id: Uuid,
    starts_on: NaiveDate,
    minutes: [i32; 7],
    saved_at: DateTime<Utc>,
}

impl WorkSchedule {
    /// `minutes`: from Monday to Sunday. `saved_at` tells it from what was there before and after
    /// it, so it has only the microseconds that the database keeps.
    pub fn new(
        company_id: Uuid,
        employee_id: Uuid,
        starts_on: NaiveDate,
        minutes: &[i32],
        saved_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let minutes = <[i32; 7]>::try_from(minutes)
            .ok()
            .filter(|week| week.iter().all(|day| (0..=DAY_MINUTES).contains(day)))
            .ok_or_else(|| DomainError::Invalid {
                field: "minutes",
                message: "Informe de 0h00 a 24h00 em cada dia.".to_string(),
            })?;
        Ok(Self {
            company_id,
            employee_id,
            starts_on,
            minutes,
            saved_at: saved_at.trunc_subsecs(6),
        })
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn starts_on(&self) -> NaiveDate {
        self.starts_on
    }

    pub fn minutes(&self) -> &[i32] {
        &self.minutes
    }

    pub fn saved_at(&self) -> DateTime<Utc> {
        self.saved_at
    }

    pub fn minutes_on(&self, date: NaiveDate) -> i64 {
        i64::from(self.minutes[date.weekday().num_days_from_monday() as usize])
    }

    /// Every day at 0h00: from its first day on, nothing is expected.
    pub fn ends_the_hours(&self) -> bool {
        self.minutes == [0; 7]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(minutes: &[i32]) -> Result<WorkSchedule, DomainError> {
        WorkSchedule::new(
            Uuid::nil(),
            Uuid::nil(),
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            minutes,
            DateTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn the_seven_amounts_go_from_monday_to_sunday() {
        let schedule = schedule(&[480, 470, 460, 450, 440, 240, 0]).unwrap();
        let on = |day| schedule.minutes_on(NaiveDate::from_ymd_opt(2026, 10, day).unwrap());

        assert_eq!(on(5), 480);
        assert_eq!(on(9), 440);
        assert_eq!(on(10), 240);
        assert_eq!(on(11), 0);
    }

    #[test]
    fn rejects_a_day_out_of_0_to_24_hours_and_a_week_without_seven_days() {
        for minutes in [
            &[480, 480, 480, 480, 480, 1441, 0][..],
            &[480, 480, 480, 480, 480, -1, 0],
            &[480; 6],
            &[480; 8],
            &[],
        ] {
            assert!(matches!(
                schedule(minutes),
                Err(DomainError::Invalid { field: "minutes", message })
                    if message == "Informe de 0h00 a 24h00 em cada dia."
            ));
        }
        assert!(schedule(&[1440; 7]).is_ok());
    }

    #[test]
    fn only_a_week_at_zero_ends_the_hours() {
        assert!(schedule(&[0; 7]).unwrap().ends_the_hours());
        assert!(!schedule(&[0, 0, 0, 0, 0, 240, 0]).unwrap().ends_the_hours());
    }
}
