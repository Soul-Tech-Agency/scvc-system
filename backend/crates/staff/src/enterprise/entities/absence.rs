use chrono::NaiveDate;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::absence_kind::AbsenceKind;
use crate::enterprise::value_objects::month::Month;

/// Whole days in a row of a registered employee: the kind and the days, never a reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Absence(AbsenceRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbsenceRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub kind: AbsenceKind,
    pub starts_on: NaiveDate,
    /// Included.
    pub ends_on: NaiveDate,
}

pub struct NewAbsence {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub kind: Option<AbsenceKind>,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

impl Absence {
    pub fn new(new: NewAbsence) -> Result<Self, DomainError> {
        Self::restore(AbsenceRecord {
            id: Uuid::now_v7(),
            company_id: new.company_id,
            employee_id: new.employee_id,
            kind: new.kind.ok_or_else(|| invalid("kind", "Escolha o tipo."))?,
            starts_on: new
                .starts_on
                .ok_or_else(|| invalid("starts_on", "Informe o primeiro dia."))?,
            ends_on: new
                .ends_on
                .ok_or_else(|| invalid("ends_on", "Informe o último dia."))?,
        })
    }

    pub fn restore(record: AbsenceRecord) -> Result<Self, DomainError> {
        if record.ends_on < record.starts_on {
            return Err(invalid(
                "ends_on",
                "O último dia não pode ser antes do primeiro.",
            ));
        }
        Ok(Self(record))
    }

    pub fn id(&self) -> Uuid {
        self.0.id
    }

    pub fn company_id(&self) -> Uuid {
        self.0.company_id
    }

    pub fn employee_id(&self) -> Uuid {
        self.0.employee_id
    }

    pub fn kind(&self) -> AbsenceKind {
        self.0.kind
    }

    pub fn starts_on(&self) -> NaiveDate {
        self.0.starts_on
    }

    pub fn ends_on(&self) -> NaiveDate {
        self.0.ends_on
    }

    pub fn covers(&self, date: NaiveDate) -> bool {
        self.0.starts_on <= date && date <= self.0.ends_on
    }

    pub fn touches(&self, month: Month) -> bool {
        self.0.starts_on <= month.last_day() && month.first_day() <= self.0.ends_on
    }

    /// The first day both cover.
    pub fn first_day_shared_with(&self, other: &Self) -> Option<NaiveDate> {
        let first = self.0.starts_on.max(other.0.starts_on);
        (self.covers(first) && other.covers(first)).then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn october(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    fn new(starts_on: Option<NaiveDate>, ends_on: Option<NaiveDate>) -> NewAbsence {
        NewAbsence {
            company_id: Uuid::nil(),
            employee_id: Uuid::nil(),
            kind: Some(AbsenceKind::Vacation),
            starts_on,
            ends_on,
        }
    }

    fn from_to(first: u32, last: u32) -> Absence {
        Absence::new(new(Some(october(first)), Some(october(last)))).unwrap()
    }

    #[test]
    fn asks_for_the_kind_and_both_days_and_refuses_a_last_day_before_the_first() {
        let refused = |absence: NewAbsence| match Absence::new(absence) {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected an invalid field, got {other:?}"),
        };
        let (first, last) = (Some(october(19)), Some(october(30)));

        assert_eq!(
            refused(NewAbsence {
                kind: None,
                ..new(first, last)
            }),
            ("kind", "Escolha o tipo.".to_string())
        );
        assert_eq!(
            refused(new(None, last)),
            ("starts_on", "Informe o primeiro dia.".to_string())
        );
        assert_eq!(
            refused(new(first, None)),
            ("ends_on", "Informe o último dia.".to_string())
        );
        assert_eq!(
            refused(new(last, first)),
            (
                "ends_on",
                "O último dia não pode ser antes do primeiro.".to_string()
            )
        );
        assert!(Absence::new(new(first, first)).is_ok());
    }

    #[test]
    fn covers_its_first_and_its_last_day() {
        let vacation = from_to(19, 30);

        assert!(!vacation.covers(october(18)));
        assert!(vacation.covers(october(19)));
        assert!(vacation.covers(october(30)));
        assert!(!vacation.covers(october(31)));
    }

    #[test]
    fn touches_a_month_with_a_single_day_of_it() {
        let across =
            Absence::new(new(Some(october(31)), NaiveDate::from_ymd_opt(2026, 12, 1))).unwrap();
        let touches = |month| across.touches(Month::parse(month).unwrap());

        assert!(!touches("2026-09"));
        assert!(touches("2026-10"));
        assert!(touches("2026-11"));
        assert!(touches("2026-12"));
        assert!(!touches("2027-01"));
    }

    #[test]
    fn says_the_first_day_it_shares_with_another() {
        let vacation = from_to(19, 30);

        assert_eq!(
            vacation.first_day_shared_with(&from_to(30, 31)),
            Some(october(30))
        );
        assert_eq!(
            vacation.first_day_shared_with(&from_to(1, 31)),
            Some(october(19))
        );
        assert_eq!(vacation.first_day_shared_with(&from_to(31, 31)), None);
        assert_eq!(vacation.first_day_shared_with(&from_to(1, 18)), None);
    }
}
