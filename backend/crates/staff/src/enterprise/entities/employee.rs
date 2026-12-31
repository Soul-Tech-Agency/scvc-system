use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::employment_kind::{EmploymentKind, EmploymentStatus};
use crate::enterprise::value_objects::salary::SalaryTerms;
use crate::enterprise::value_objects::text::{JOB_TITLE, NOTES};

pub const TERMINATION_MESSAGE: &str =
    "O desligamento não pode ser antes da admissão nem da última marcação de ponto.";
pub const ADMISSION_AFTER_PUNCH_MESSAGE: &str =
    "A admissão não pode ser depois da primeira marcação de ponto.";
pub const REHIRE_MESSAGE: &str = "A admissão deve ser depois do último desligamento desta pessoa.";
pub const OVERLAP_MESSAGE: &str =
    "O desligamento não pode passar da admissão do vínculo seguinte desta pessoa.";

/// A punch that counts after the last day, new or left from before the dismissals were checked:
/// which date, and the two ways out.
pub fn punched_after(last_day: NaiveDate, punched_on: NaiveDate) -> DomainError {
    let (last_day, punched_on) = (last_day.format("%d/%m/%Y"), punched_on.format("%d/%m/%Y"));
    invalid(
        "terminated_on",
        &format!(
            "Há marcação de ponto em {punched_on}, depois do último dia ({last_day}). No ponto do funcionário, desconsidere as marcações depois do último dia, ou mude o desligamento para {punched_on} ou depois."
        ),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Employee {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    kind: EmploymentKind,
    user_id: Option<Uuid>,
    job_title: String,
    admitted_on: NaiveDate,
    terminated_on: Option<NaiveDate>,
    notes: Option<String>,
    expected_to_punch: Option<bool>,
    cost_center_id: Option<Uuid>,
    salary: Option<SalaryTerms>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct NewEmployee<'a> {
    pub company_id: Uuid,
    pub partner_id: Uuid,
    pub kind: Option<&'a str>,
    pub user_id: Option<Uuid>,
    pub job_title: Option<&'a str>,
    pub admitted_on: Option<NaiveDate>,
    pub notes: Option<&'a str>,
}

pub struct EmployeeRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub partner_id: Uuid,
    pub kind: EmploymentKind,
    pub user_id: Option<Uuid>,
    pub job_title: String,
    pub admitted_on: NaiveDate,
    pub terminated_on: Option<NaiveDate>,
    pub notes: Option<String>,
    pub expected_to_punch: Option<bool>,
    pub cost_center_id: Option<Uuid>,
    pub salary: Option<SalaryTerms>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

impl Employee {
    pub fn new(input: NewEmployee<'_>) -> Result<Self, DomainError> {
        let kind = input.kind.map(str::trim).filter(|kind| !kind.is_empty());
        let kind = EmploymentKind::parse(kind.ok_or_else(|| {
            invalid(
                "kind",
                "Informe se o funcionário é Registrado, PJ ou Diarista.",
            )
        })?)?;
        let job_title = JOB_TITLE.required(input.job_title)?;
        let admitted_on = input
            .admitted_on
            .ok_or_else(|| invalid("admitted_on", "Informe a data de admissão."))?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: input.company_id,
            partner_id: input.partner_id,
            kind,
            user_id: input.user_id,
            job_title,
            admitted_on,
            terminated_on: None,
            notes: NOTES.optional(input.notes)?,
            expected_to_punch: None,
            cost_center_id: None,
            salary: None,
            version: 1,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: EmployeeRecord) -> Result<Self, DomainError> {
        if record
            .terminated_on
            .is_some_and(|date| date < record.admitted_on)
        {
            return Err(invalid("terminated_on", TERMINATION_MESSAGE));
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            partner_id: record.partner_id,
            kind: record.kind,
            user_id: record.user_id,
            job_title: record.job_title,
            admitted_on: record.admitted_on,
            terminated_on: record.terminated_on,
            notes: record.notes,
            expected_to_punch: record.expected_to_punch,
            cost_center_id: record.cost_center_id,
            salary: record.salary.filter(|_| record.kind.has_fixed_salary()),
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

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn kind(&self) -> EmploymentKind {
        self.kind
    }

    pub fn user_id(&self) -> Option<Uuid> {
        self.user_id
    }

    pub fn job_title(&self) -> &str {
        &self.job_title
    }

    pub fn admitted_on(&self) -> NaiveDate {
        self.admitted_on
    }

    pub fn terminated_on(&self) -> Option<NaiveDate> {
        self.terminated_on
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    /// The choice made for this person; `None` follows the kind (FOL F16).
    pub fn expected_to_punch(&self) -> Option<bool> {
        self.expected_to_punch
    }

    pub fn change_expected_to_punch(&mut self, expected: Option<bool>) {
        self.expected_to_punch = expected;
    }

    /// The payroll cost center his cost goes to by default; `None` is no sector (FOL F14).
    pub fn cost_center_id(&self) -> Option<Uuid> {
        self.cost_center_id
    }

    pub fn change_cost_center(&mut self, cost_center_id: Option<Uuid>) {
        self.cost_center_id = cost_center_id;
    }

    /// Whether the day view lists him on a day without a punch, so his absence shows.
    pub fn shows_without_punches(&self) -> bool {
        self.expected_to_punch
            .unwrap_or(self.kind == EmploymentKind::Registered)
    }

    /// The fixed salary (Registrado and PJ only); `None` for a Diarista and for
    /// employees registered before the salary existed (AC-26).
    pub fn salary(&self) -> Option<&SalaryTerms> {
        self.salary.as_ref()
    }

    pub fn set_salary(&mut self, salary: Option<SalaryTerms>) {
        self.salary = salary.filter(|_| self.kind.has_fixed_salary());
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

    /// The people an audit record about him concerns: his partner and his linked user.
    pub fn subject_ids(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = [Some(self.partner_id), self.user_id]
            .into_iter()
            .flatten()
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn works_on(&self, date: NaiveDate) -> bool {
        self.admitted_on <= date && self.terminated_on.is_none_or(|last| last >= date)
    }

    pub fn is_current_on(&self, date: NaiveDate) -> bool {
        !self.is_removed() && self.works_on(date)
    }

    pub fn status(&self, today: NaiveDate) -> EmploymentStatus {
        if self.terminated_on.is_some_and(|last| last < today) {
            EmploymentStatus::Terminated
        } else {
            EmploymentStatus::Active
        }
    }

    /// The day after `terminated_on` came: the access ends (#88). Never for a removed record.
    #[cfg(test)]
    pub fn termination_in_effect(&self, today: NaiveDate) -> bool {
        !self.is_removed() && self.status(today) == EmploymentStatus::Terminated
    }

    /// Another record of the company, not removed and not ended on `today`, linked to the same
    /// account keeps the access after this one's last day. The partner may be another one: a
    /// person who left as an employee and came back as a contractor (PJ).
    #[cfg(test)]
    pub fn keeps_the_access(&self, others: &[Employee], today: NaiveDate) -> bool {
        self.terminated_on.is_some()
            && others.iter().any(|other| {
                other.id != self.id
                    && other.company_id == self.company_id
                    && other.user_id.is_some()
                    && other.user_id == self.user_id
                    && !other.is_removed()
                    && other.terminated_on.is_none_or(|last| last >= today)
            })
    }

    pub fn holds_uniqueness(&self) -> bool {
        !self.is_removed() && self.terminated_on.is_none()
    }

    pub fn change_job_title(&mut self, job_title: Option<&str>) -> Result<(), DomainError> {
        self.job_title = JOB_TITLE.required(job_title)?;
        Ok(())
    }

    pub fn change_notes(&mut self, notes: Option<&str>) -> Result<(), DomainError> {
        self.notes = NOTES.optional(notes)?;
        Ok(())
    }

    pub fn link(&mut self, user_id: Option<Uuid>) {
        self.user_id = user_id;
    }

    pub fn change_admission(&mut self, admitted_on: NaiveDate) {
        self.admitted_on = admitted_on;
    }

    pub fn change_termination(&mut self, terminated_on: Option<NaiveDate>) {
        self.terminated_on = terminated_on;
    }

    pub fn check_dates(&self, valid_punches: Option<PunchSpan>) -> Result<(), DomainError> {
        if let Some(span) = valid_punches
            && self.admitted_on > span.first
        {
            return Err(invalid("admitted_on", ADMISSION_AFTER_PUNCH_MESSAGE));
        }
        let Some(last_day) = self.terminated_on else {
            return Ok(());
        };
        if last_day < self.admitted_on {
            return Err(invalid("terminated_on", TERMINATION_MESSAGE));
        }
        match valid_punches {
            Some(span) if last_day < span.last => Err(punched_after(last_day, span.last)),
            _ => Ok(()),
        }
    }

    fn overlaps(&self, other: &Employee) -> bool {
        self.admitted_on <= other.terminated_on.unwrap_or(NaiveDate::MAX)
            && other.admitted_on <= self.terminated_on.unwrap_or(NaiveDate::MAX)
    }

    fn overlapping<'a>(&self, same_person: &'a [Employee]) -> Vec<&'a Employee> {
        same_person
            .iter()
            .filter(|other| other.id != self.id && other.partner_id == self.partner_id)
            .filter(|other| !other.is_removed() && self.overlaps(other))
            .collect()
    }

    pub fn check_hire_overlap(&self, same_person: &[Employee]) -> Result<(), DomainError> {
        if self.overlapping(same_person).is_empty() {
            Ok(())
        } else {
            Err(invalid("admitted_on", REHIRE_MESSAGE))
        }
    }

    pub fn check_overlap(&self, same_person: &[Employee]) -> Result<(), DomainError> {
        let overlapping = self.overlapping(same_person);
        if overlapping
            .iter()
            .any(|other| other.admitted_on <= self.admitted_on)
        {
            return Err(invalid("admitted_on", REHIRE_MESSAGE));
        }
        if !overlapping.is_empty() {
            return Err(invalid("terminated_on", OVERLAP_MESSAGE));
        }
        Ok(())
    }

    pub fn terminate(
        &mut self,
        terminated_on: Option<NaiveDate>,
        valid_punches: Option<PunchSpan>,
    ) -> Result<(), DomainError> {
        let last_day = terminated_on
            .ok_or_else(|| invalid("terminated_on", "Informe a data do desligamento."))?;
        self.terminated_on = Some(last_day);
        self.check_dates(valid_punches)
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }

    pub fn mark_saved(&mut self) {
        self.version += 1;
    }

    #[cfg(test)]
    pub fn clear_personal_texts(&mut self) {
        self.job_title = String::new();
        self.notes = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PunchSpan {
    pub first: NaiveDate,
    pub last: NaiveDate,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn input<'a>() -> NewEmployee<'a> {
        NewEmployee {
            company_id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            kind: Some("registered"),
            user_id: None,
            job_title: Some("  Operador de secador "),
            admitted_on: Some(date("2024-03-01")),
            notes: Some("  "),
        }
    }

    fn field_of(result: Result<impl std::fmt::Debug, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn a_new_employee_is_active_with_trimmed_texts() {
        let employee = Employee::new(input()).unwrap();

        assert_eq!(employee.job_title(), "Operador de secador");
        assert_eq!(employee.notes(), None);
        assert_eq!(employee.kind(), EmploymentKind::Registered);
        assert_eq!(employee.version(), 1);
        assert_eq!(
            employee.status(date("2026-10-16")),
            EmploymentStatus::Active
        );
        assert!(employee.holds_uniqueness());
    }

    #[test]
    fn requires_a_kind_a_job_title_and_an_admission() {
        assert_eq!(
            field_of(Employee::new(NewEmployee {
                kind: None,
                ..input()
            })),
            "kind"
        );
        assert_eq!(
            field_of(Employee::new(NewEmployee {
                kind: Some("intern"),
                ..input()
            })),
            "kind"
        );
        assert_eq!(
            field_of(Employee::new(NewEmployee {
                job_title: Some(" "),
                ..input()
            })),
            "job_title"
        );
        assert_eq!(
            field_of(Employee::new(NewEmployee {
                admitted_on: None,
                ..input()
            })),
            "admitted_on"
        );
    }

    #[test]
    fn is_current_from_admission_through_the_termination_day() {
        let mut employee = Employee::new(input()).unwrap();
        employee.terminate(Some(date("2026-09-30")), None).unwrap();

        assert!(!employee.is_current_on(date("2024-02-29")));
        assert!(employee.is_current_on(date("2024-03-01")));
        assert!(employee.is_current_on(date("2026-09-30")));
        assert!(!employee.is_current_on(date("2026-10-01")));
        assert_eq!(
            employee.status(date("2026-09-30")),
            EmploymentStatus::Active
        );
        assert_eq!(
            employee.status(date("2026-10-01")),
            EmploymentStatus::Terminated
        );
        assert!(!employee.holds_uniqueness());
    }

    #[test]
    fn a_removed_employee_is_never_current() {
        let mut employee = Employee::new(input()).unwrap();
        employee.remove();

        assert!(!employee.is_current_on(date("2026-10-16")));
        assert!(!employee.holds_uniqueness());
    }

    #[test]
    fn termination_is_not_before_admission_nor_the_last_valid_punch() {
        let span = PunchSpan {
            first: date("2024-03-04"),
            last: date("2026-09-30"),
        };
        let mut employee = Employee::new(input()).unwrap();

        assert_eq!(
            field_of(employee.terminate(Some(date("2024-02-28")), None)),
            "terminated_on"
        );
        assert!(matches!(
            employee.terminate(Some(date("2026-09-29")), Some(span)),
            Err(DomainError::Invalid { field: "terminated_on", message })
                if message == "Há marcação de ponto em 30/09/2026, depois do último dia (29/09/2026). No ponto do funcionário, desconsidere as marcações depois do último dia, ou mude o desligamento para 30/09/2026 ou depois."
        ));
        assert_eq!(
            field_of(employee.terminate(None, Some(span))),
            "terminated_on"
        );
        assert!(
            employee
                .terminate(Some(date("2026-09-30")), Some(span))
                .is_ok()
        );
    }

    #[test]
    fn admission_is_not_after_the_first_valid_punch() {
        let span = PunchSpan {
            first: date("2024-03-04"),
            last: date("2024-03-04"),
        };
        let mut employee = Employee::new(input()).unwrap();
        employee.change_admission(date("2024-03-05"));

        assert_eq!(field_of(employee.check_dates(Some(span))), "admitted_on");
        employee.change_admission(date("2024-03-04"));
        assert!(employee.check_dates(Some(span)).is_ok());
    }

    #[test]
    fn a_rehire_is_admitted_after_the_previous_termination() {
        let mut previous = Employee::new(input()).unwrap();
        previous.terminate(Some(date("2026-09-30")), None).unwrap();
        let rehired = |admitted_on: &str| {
            Employee::new(NewEmployee {
                company_id: previous.company_id(),
                partner_id: previous.partner_id(),
                admitted_on: Some(date(admitted_on)),
                ..input()
            })
            .unwrap()
        };

        assert_eq!(
            field_of(rehired("2026-09-30").check_overlap(std::slice::from_ref(&previous))),
            "admitted_on"
        );
        assert!(
            rehired("2026-10-01")
                .check_overlap(std::slice::from_ref(&previous))
                .is_ok()
        );
    }

    #[test]
    fn the_periods_of_one_person_never_overlap() {
        let mut earlier = Employee::new(input()).unwrap();
        earlier.terminate(Some(date("2026-09-30")), None).unwrap();
        let mut later = Employee::new(NewEmployee {
            company_id: earlier.company_id(),
            partner_id: earlier.partner_id(),
            admitted_on: Some(date("2026-10-01")),
            ..input()
        })
        .unwrap();
        let others = [earlier.clone(), later.clone()];

        earlier.change_termination(Some(date("2026-10-01")));
        let past_the_next_admission = earlier.check_overlap(&others);
        earlier.change_termination(None);
        let undone = earlier.check_overlap(&others);
        later.change_admission(date("2026-09-15"));
        let moved_back = later.check_overlap(&others);
        let mut removed = others[1].clone();
        removed.remove();
        let with_removed = earlier.check_overlap(&[others[0].clone(), removed]);

        assert_eq!(field_of(past_the_next_admission), "terminated_on");
        assert_eq!(field_of(undone), "terminated_on");
        assert_eq!(field_of(moved_back), "admitted_on");
        assert!(with_removed.is_ok());
        assert!(matches!(
            earlier.check_overlap(&others),
            Err(DomainError::Invalid { message, .. }) if message == OVERLAP_MESSAGE
        ));
    }

    #[test]
    fn a_hire_overlapping_any_record_of_the_person_is_invalid_on_admitted_on() {
        let mut existing = Employee::new(input()).unwrap();
        existing.terminate(Some(date("2025-01-31")), None).unwrap();
        let hire = |admitted_on: &str| {
            Employee::new(NewEmployee {
                company_id: existing.company_id(),
                partner_id: existing.partner_id(),
                admitted_on: Some(date(admitted_on)),
                ..input()
            })
            .unwrap()
        };
        let others = std::slice::from_ref(&existing);

        assert_eq!(
            field_of(hire("2020-01-01").check_hire_overlap(others)),
            "admitted_on"
        );
        assert_eq!(
            field_of(hire("2024-06-01").check_hire_overlap(others)),
            "admitted_on"
        );
        assert!(hire("2025-02-01").check_hire_overlap(others).is_ok());
    }

    #[test]
    fn clearing_personal_texts_keeps_the_dates() {
        let mut employee = Employee::new(NewEmployee {
            notes: Some("Turno da noite"),
            ..input()
        })
        .unwrap();
        employee.clear_personal_texts();

        assert_eq!(employee.job_title(), "");
        assert_eq!(employee.notes(), None);
        assert_eq!(employee.admitted_on(), date("2024-03-01"));
    }

    #[test]
    fn the_choice_of_showing_without_punches_wins_over_the_kind() {
        let of_kind = |kind: &'static str| {
            Employee::new(NewEmployee {
                kind: Some(kind),
                ..input()
            })
            .unwrap()
        };

        for (kind, by_kind) in [
            ("registered", true),
            ("contractor", false),
            ("day_laborer", false),
        ] {
            let mut employee = of_kind(kind);
            assert_eq!(employee.expected_to_punch(), None);
            assert_eq!(employee.shows_without_punches(), by_kind, "{kind}");
            for choice in [true, false] {
                employee.change_expected_to_punch(Some(choice));
                assert_eq!(employee.shows_without_punches(), choice, "{kind}");
            }
        }
    }

    #[test]
    fn restore_refuses_a_termination_before_admission() {
        let employee = Employee::new(input()).unwrap();
        let record = EmployeeRecord {
            id: employee.id(),
            company_id: employee.company_id(),
            partner_id: employee.partner_id(),
            kind: employee.kind(),
            user_id: None,
            job_title: String::new(),
            admitted_on: date("2024-03-01"),
            terminated_on: Some(date("2024-02-01")),
            notes: None,
            expected_to_punch: None,
            cost_center_id: None,
            salary: None,
            version: 1,
            created_at: employee.created_at(),
            deleted_at: None,
        };

        assert!(Employee::restore(record).is_err());
    }
}
