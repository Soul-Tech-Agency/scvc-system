use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::calendar::{date_of, to_the_minute, to_the_second};
use crate::enterprise::value_objects::pairing::PunchRole;
use crate::enterprise::value_objects::punch_origin::PunchOrigin;
use crate::enterprise::value_objects::text::ADJUSTMENT_REASON;

pub const NOT_AN_EMPLOYEE_MESSAGE: &str =
    "Você não está cadastrado como funcionário ativo desta companhia.";
pub const PUNCHED_AT_MESSAGE: &str =
    "O horário não pode ser no futuro nem fora do período de trabalho do funcionário.";
pub const DISREGARDED_MESSAGE: &str = "Esta marcação foi desconsiderada.";

/// The role the employee picked against the system's suggestion. It stays recorded even when the
/// office doesn't accept it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChoice {
    pub role: PunchRole,
    pub check: Option<RoleCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleCheck {
    pub accepted: bool,
    pub by: Uuid,
    pub at: DateTime<Utc>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimePunch {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    punched_at: DateTime<Utc>,
    origin: PunchOrigin,
    disregarded: bool,
    choice: Option<RoleChoice>,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct TimePunchRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub punched_at: DateTime<Utc>,
    pub origin: PunchOrigin,
    pub disregarded: bool,
    pub choice: Option<RoleChoice>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

pub fn not_an_employee() -> DomainError {
    DomainError::Rule {
        code: "not_an_employee",
        message: NOT_AN_EMPLOYEE_MESSAGE.to_string(),
    }
}

fn disregarded() -> DomainError {
    DomainError::Rule {
        code: "punch_disregarded",
        message: DISREGARDED_MESSAGE.to_string(),
    }
}

fn typed_time(
    employee: &Employee,
    at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Result<DateTime<Utc>, DomainError> {
    let at = at.map(to_the_minute).ok_or_else(|| DomainError::Invalid {
        field: "punched_at",
        message: "Informe o horário.".to_string(),
    })?;
    if at > now || !employee.works_on(date_of(at)) {
        return Err(DomainError::Invalid {
            field: "punched_at",
            message: PUNCHED_AT_MESSAGE.to_string(),
        });
    }
    Ok(at)
}

impl TimePunch {
    pub fn new(
        employee: &Employee,
        origin: PunchOrigin,
        at: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let punched_at = match origin {
            PunchOrigin::Employee => {
                if !employee.is_current_on(date_of(now)) {
                    return Err(not_an_employee());
                }
                to_the_second(now)
            }
            PunchOrigin::Manager => typed_time(employee, at, now)?,
        };
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: employee.company_id(),
            employee_id: employee.id(),
            punched_at,
            origin,
            disregarded: false,
            choice: None,
            version: 1,
            created_at: now,
        })
    }

    pub fn restore(record: TimePunchRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            employee_id: record.employee_id,
            punched_at: record.punched_at,
            origin: record.origin,
            disregarded: record.disregarded,
            choice: record.choice,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn counts_after(&self, last_day: Option<NaiveDate>) -> bool {
        !self.disregarded && last_day.is_some_and(|last_day| date_of(self.punched_at) > last_day)
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn punched_at(&self) -> DateTime<Utc> {
        self.punched_at
    }

    pub fn origin(&self) -> PunchOrigin {
        self.origin
    }

    pub fn disregarded(&self) -> bool {
        self.disregarded
    }

    pub fn choice(&self) -> Option<&RoleChoice> {
        self.choice.as_ref()
    }

    /// The role that decides the pair; `None` leaves it to the order of the punches.
    pub fn decided_role(&self) -> Option<PunchRole> {
        self.choice
            .as_ref()
            .filter(|choice| choice.check.as_ref().is_none_or(|check| check.accepted))
            .map(|choice| choice.role)
    }

    pub fn role_to_check(&self) -> bool {
        self.choice
            .as_ref()
            .is_some_and(|choice| choice.check.is_none())
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn change(
        &mut self,
        employee: &Employee,
        at: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if self.disregarded {
            return Err(disregarded());
        }
        self.punched_at = typed_time(employee, at, now)?;
        Ok(())
    }

    pub fn disregard(&mut self) -> Result<(), DomainError> {
        if self.disregarded {
            return Err(disregarded());
        }
        self.disregarded = true;
        Ok(())
    }

    pub fn choose_role(&mut self, role: PunchRole) {
        self.choice = Some(RoleChoice { role, check: None });
    }

    /// Once per choice; going back to the system's role needs a reason.
    pub fn check_role(
        &mut self,
        accepted: bool,
        reason: Option<&str>,
        by: Uuid,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if self.disregarded {
            return Err(disregarded());
        }
        let Some(choice) = self.choice.as_mut().filter(|choice| choice.check.is_none()) else {
            return Err(DomainError::Rule {
                code: "role_not_to_check",
                message: "Esta marcação não tem escolha para conferir.".to_string(),
            });
        };
        let reason = if accepted {
            ADJUSTMENT_REASON.optional(reason)?
        } else {
            Some(ADJUSTMENT_REASON.required(reason)?)
        };
        choice.check = Some(RoleCheck {
            accepted,
            by,
            at,
            reason,
        });
        Ok(())
    }

    pub fn mark_saved(&mut self) {
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, NaiveDate};

    use super::*;
    use crate::enterprise::entities::employee::NewEmployee;

    fn moment(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn employee(admitted_on: &str, terminated_on: Option<&str>) -> Employee {
        let mut employee = Employee::new(NewEmployee {
            company_id: Uuid::now_v7(),
            partner_id: Uuid::now_v7(),
            kind: Some("registered"),
            user_id: Some(Uuid::now_v7()),
            job_title: Some("Operador de secador"),
            admitted_on: Some(admitted_on.parse::<NaiveDate>().unwrap()),
            notes: None,
        })
        .unwrap();
        if let Some(last_day) = terminated_on {
            employee
                .terminate(Some(last_day.parse().unwrap()), None)
                .unwrap();
        }
        employee
    }

    fn field_of(result: Result<impl std::fmt::Debug, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn an_own_punch_takes_the_servers_time_to_the_second() {
        let now = moment("2026-10-16T10:58:07.400Z");
        let punch = TimePunch::new(
            &employee("2024-03-01", None),
            PunchOrigin::Employee,
            None,
            now,
        )
        .unwrap();

        assert_eq!(punch.punched_at(), moment("2026-10-16T10:58:07Z"));
        assert_eq!(punch.origin(), PunchOrigin::Employee);
        assert!(!punch.disregarded());
    }

    #[test]
    fn only_a_current_employee_punches() {
        let now = moment("2026-10-16T10:58:00Z");

        for worker in [
            employee("2026-10-17", None),
            employee("2024-03-01", Some("2026-10-15")),
        ] {
            assert!(matches!(
                TimePunch::new(&worker, PunchOrigin::Employee, None, now),
                Err(DomainError::Rule {
                    code: "not_an_employee",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_typed_punch_is_to_the_minute_within_the_employment_and_not_in_the_future() {
        let worker = employee("2026-10-01", Some("2026-10-20"));
        let now = moment("2026-10-17T12:00:00Z");

        let punch = TimePunch::new(
            &worker,
            PunchOrigin::Manager,
            Some(moment("2026-10-16T20:30:45Z")),
            now,
        )
        .unwrap();
        assert_eq!(punch.punched_at(), moment("2026-10-16T20:30:00Z"));

        let later = moment("2026-10-30T12:00:00Z");
        for (at, now) in [
            (now + Duration::minutes(2), now),
            (moment("2026-10-01T02:59:00Z"), later),
            (moment("2026-10-21T03:00:00Z"), later),
        ] {
            assert_eq!(
                field_of(TimePunch::new(&worker, PunchOrigin::Manager, Some(at), now)),
                "punched_at"
            );
        }
        assert_eq!(
            field_of(TimePunch::new(&worker, PunchOrigin::Manager, None, now)),
            "punched_at"
        );
    }

    #[test]
    fn a_disregarded_punch_neither_changes_nor_is_disregarded_again() {
        let worker = employee("2024-03-01", None);
        let now = moment("2026-10-16T12:00:00Z");
        let mut punch = TimePunch::new(&worker, PunchOrigin::Employee, None, now).unwrap();

        punch.disregard().unwrap();

        assert!(punch.disregarded());
        for result in [
            punch.disregard(),
            punch.change(&worker, Some(moment("2026-10-16T11:00:00Z")), now),
        ] {
            assert!(matches!(
                result,
                Err(DomainError::Rule {
                    code: "punch_disregarded",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_choice_decides_until_the_office_goes_back_to_the_systems_role() {
        let worker = employee("2024-03-01", None);
        let now = moment("2026-10-16T12:00:00Z");
        let by = Uuid::now_v7();
        let mut punch = TimePunch::new(&worker, PunchOrigin::Employee, None, now).unwrap();
        assert_eq!((punch.decided_role(), punch.role_to_check()), (None, false));

        punch.choose_role(PunchRole::Saida);
        assert_eq!(
            (punch.decided_role(), punch.role_to_check()),
            (Some(PunchRole::Saida), true)
        );
        assert_eq!(field_of(punch.check_role(false, None, by, now)), "reason");

        let mut accepted = punch.clone();
        accepted.check_role(true, None, by, now).unwrap();
        punch
            .check_role(false, Some("Era o almoço"), by, now)
            .unwrap();

        assert_eq!(accepted.decided_role(), Some(PunchRole::Saida));
        assert_eq!(punch.decided_role(), None);
        assert_eq!(punch.choice().unwrap().role, PunchRole::Saida);
        for mut checked in [
            accepted,
            punch,
            TimePunch::new(&worker, PunchOrigin::Employee, None, now).unwrap(),
        ] {
            assert!(!checked.role_to_check());
            assert!(matches!(
                checked.check_role(true, None, by, now),
                Err(DomainError::Rule {
                    code: "role_not_to_check",
                    ..
                })
            ));
        }
    }

    #[test]
    fn changing_takes_the_typed_time() {
        let worker = employee("2024-03-01", None);
        let now = moment("2026-10-16T12:00:00Z");
        let mut punch = TimePunch::new(&worker, PunchOrigin::Employee, None, now).unwrap();

        punch
            .change(&worker, Some(moment("2026-10-16T10:50:30Z")), now)
            .unwrap();

        assert_eq!(punch.punched_at(), moment("2026-10-16T10:50:00Z"));
    }
}
