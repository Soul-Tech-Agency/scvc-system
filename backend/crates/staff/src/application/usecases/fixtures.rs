use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fakes::clock::FixedClock;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::finance_directory::DirectoryCategoryKind;
use crate::application::repositories::fakes::store::FakeStore;
use crate::application::usecases::time_sheet::SheetSources;
use crate::enterprise::entities::absence::{Absence, NewAbsence};
use crate::enterprise::entities::employee::{Employee, NewEmployee};
use crate::enterprise::entities::time_punch::{TimePunch, TimePunchRecord};
use crate::enterprise::entities::time_sheet_closing::{
    NewClosing, TimeSheetClosing, TimeSheetClosingRecord,
};
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::absence_kind::AbsenceKind;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::PunchRole;
use crate::enterprise::value_objects::punch_origin::PunchOrigin;

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        true,
        BTreeSet::new(),
    )
}

pub fn member(company_id: Uuid, granted: &[&str]) -> Actor {
    user(company_id, Uuid::now_v7(), granted)
}

pub fn user(company_id: Uuid, user_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        user_id,
        company_id,
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn integration(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub fn today() -> NaiveDate {
    date_of(Utc::now())
}

pub fn days_ago(days: i64) -> NaiveDate {
    today() - Duration::days(days)
}

pub fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

pub fn at(day: NaiveDate, time: &str) -> DateTime<Utc> {
    let time = NaiveTime::parse_from_str(time, "%H:%M").unwrap();
    Sao_Paulo
        .from_local_datetime(&day.and_time(time))
        .earliest()
        .unwrap()
        .with_timezone(&Utc)
}

fn error_of<T>(result: Result<T, UseCaseError>) -> UseCaseError {
    match result {
        Err(error) => error,
        Ok(_) => panic!("expected an error, got a success"),
    }
}

pub fn rule_code<T>(result: Result<T, UseCaseError>) -> &'static str {
    match error_of(result) {
        UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
        other => panic!("expected a rule, got {other:?}"),
    }
}

pub fn invalid_field<T>(result: Result<T, UseCaseError>) -> &'static str {
    match error_of(result) {
        UseCaseError::Domain(DomainError::Invalid { field, .. }) => field,
        other => panic!("expected an invalid field, got {other:?}"),
    }
}

pub fn conflict_code<T>(result: Result<T, UseCaseError>) -> &'static str {
    match error_of(result) {
        UseCaseError::Conflict { code, .. } => code,
        other => panic!("expected a conflict, got {other:?}"),
    }
}

/// 8h00 from Monday to Friday and 4h00 on Saturdays.
pub const FULL_WEEK: [i32; 7] = [480, 480, 480, 480, 480, 240, 0];

pub struct World {
    pub company_id: Uuid,
    pub store: Arc<FakeStore>,
    pub jose: Employee,
    pub maria: Employee,
    pub antonio: Employee,
    pub jose_user: Uuid,
    pub antonio_user: Uuid,
    pub manager_user: Uuid,
    pub outsider_user: Uuid,
    pub carlos_partner: Uuid,
    pub pedro_partner: Uuid,
    /// An expense category of the company ("Salários").
    pub salary_category: Uuid,
    /// An income category of the company.
    pub income_category: Uuid,
}

/// A clock at 10:00 in Brasília on `day`.
pub fn clock_on(day: &str) -> Arc<FixedClock> {
    Arc::new(FixedClock(at(date(day), "10:00")))
}

fn hire(
    company_id: Uuid,
    kind: &str,
    user_id: Option<Uuid>,
    job_title: &str,
    admitted_on: NaiveDate,
) -> Employee {
    Employee::new(NewEmployee {
        company_id,
        partner_id: Uuid::now_v7(),
        kind: Some(kind),
        user_id,
        job_title: Some(job_title),
        admitted_on: Some(admitted_on),
        notes: None,
    })
    .unwrap()
}

impl World {
    pub fn new() -> Self {
        let company_id = Uuid::now_v7();
        let jose_user = Uuid::now_v7();
        let antonio_user = Uuid::now_v7();
        let jose = hire(
            company_id,
            "registered",
            Some(jose_user),
            "Operador de secador",
            date("2024-03-01"),
        );
        let maria = hire(
            company_id,
            "registered",
            None,
            "Serviços gerais",
            date("2024-05-01"),
        );
        let antonio = hire(
            company_id,
            "day_laborer",
            Some(antonio_user),
            "Colheita",
            date("2024-06-01"),
        );
        let store = FakeStore::default()
            .with_employee(jose.clone())
            .with_employee(maria.clone())
            .with_employee(antonio.clone());
        Self {
            company_id,
            store: Arc::new(store),
            jose,
            maria,
            antonio,
            jose_user,
            antonio_user,
            manager_user: Uuid::now_v7(),
            outsider_user: Uuid::now_v7(),
            carlos_partner: Uuid::now_v7(),
            pedro_partner: Uuid::now_v7(),
            salary_category: Uuid::now_v7(),
            income_category: Uuid::now_v7(),
        }
    }

    pub fn salary_ports(&self, today: &str) -> crate::application::usecases::employee::SalaryPorts {
        self.salary_ports_at(clock_on(today))
    }

    /// With the real time, for tests written with dates relative to today.
    pub fn salary_ports_now(&self) -> crate::application::usecases::employee::SalaryPorts {
        self.salary_ports_at(Arc::new(FixedClock(Utc::now())))
    }

    pub fn salary_ports_at(
        &self,
        clock: Arc<dyn crate::application::ports::clock::Clock>,
    ) -> crate::application::usecases::employee::SalaryPorts {
        crate::application::usecases::employee::SalaryPorts {
            ledger: self.store.clone(),
            finance: Arc::new(self.finance()),
            clock,
        }
    }

    pub fn finance(&self) -> FakeFinanceDirectory {
        FakeFinanceDirectory::default()
            .category(
                self.company_id,
                self.salary_category,
                "Salários",
                DirectoryCategoryKind::Expense,
            )
            .category(
                self.company_id,
                self.income_category,
                "Vendas",
                DirectoryCategoryKind::Income,
            )
    }

    pub fn partners(&self) -> FakePartnerDirectory {
        let employee = [PartnerType::Employee];
        FakePartnerDirectory::default()
            .with(
                self.company_id,
                self.jose.partner_id(),
                "José da Silva",
                "52998224725",
                &employee,
            )
            .with(
                self.company_id,
                self.maria.partner_id(),
                "Maria Souza",
                "11144477735",
                &employee,
            )
            .with(
                self.company_id,
                self.antonio.partner_id(),
                "Antônio Lima",
                "39053344705",
                &employee,
            )
            .with(
                self.company_id,
                self.carlos_partner,
                "Carlos Pereira",
                "28625587887",
                &[PartnerType::Employee, PartnerType::Producer],
            )
            .with(
                self.company_id,
                self.pedro_partner,
                "Pedro Alves",
                "71428793860",
                &[PartnerType::Producer],
            )
            .with_phone(self.company_id, self.maria.partner_id(), "+5514966665555")
    }

    pub fn memberships(&self) -> FakeMembershipDirectory {
        FakeMembershipDirectory::default()
            .member(self.company_id, self.jose_user, "José", "14999999999")
            .member(self.company_id, self.antonio_user, "Antônio", "14988888888")
            .member(
                self.company_id,
                self.manager_user,
                "Ana Gestora",
                "14977777777",
            )
            .user(self.outsider_user, "Fulano")
    }

    pub fn companies(&self) -> FakeCompanyDirectory {
        FakeCompanyDirectory::default().with(self.company_id, "Cerealista Magno", "12345678000195")
    }

    pub fn sources(&self) -> SheetSources {
        SheetSources {
            punches: self.store.clone(),
            closings: self.store.clone(),
            schedules: self.store.clone(),
            absences: self.store.clone(),
            partners: Arc::new(self.partners()),
            memberships: Arc::new(self.memberships()),
            companies: Arc::new(self.companies()),
        }
    }

    pub fn jose_actor(&self) -> Actor {
        user(self.company_id, self.jose_user, &[])
    }

    pub fn antonio_actor(&self) -> Actor {
        user(self.company_id, self.antonio_user, &[])
    }

    pub fn manager(&self, granted: &[&str]) -> Actor {
        user(self.company_id, self.manager_user, granted)
    }

    pub fn owner_with_name(&self) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            self.manager_user,
            self.company_id,
            true,
            BTreeSet::new(),
        )
    }

    pub fn punch(&self, employee: &Employee, moment: DateTime<Utc>) -> TimePunch {
        let punch = TimePunch::restore(TimePunchRecord {
            id: Uuid::now_v7(),
            company_id: employee.company_id(),
            employee_id: employee.id(),
            punched_at: moment,
            origin: PunchOrigin::Employee,
            disregarded: false,
            choice: None,
            version: 1,
            created_at: moment,
        })
        .unwrap();
        self.store.add_punch(punch.clone());
        punch
    }

    pub fn punch_choosing(
        &self,
        employee: &Employee,
        moment: DateTime<Utc>,
        role: PunchRole,
    ) -> TimePunch {
        let mut punch = TimePunch::new(employee, PunchOrigin::Employee, None, moment).unwrap();
        punch.choose_role(role);
        self.store.add_punch(punch.clone());
        punch
    }

    pub fn punches(&self, employee: &Employee, day: NaiveDate, times: &[&str]) -> Vec<TimePunch> {
        times
            .iter()
            .map(|time| self.punch(employee, at(day, time)))
            .collect()
    }

    /// Saved a minute ago, so a change made now is always another one.
    pub fn schedule(
        &self,
        employee: &Employee,
        starts_on: &str,
        minutes: [i32; 7],
    ) -> WorkSchedule {
        let schedule = WorkSchedule::new(
            employee.company_id(),
            employee.id(),
            date(starts_on),
            &minutes,
            Utc::now() - Duration::minutes(1),
        )
        .unwrap();
        self.store.add_schedule(schedule.clone());
        schedule
    }

    pub fn absence(&self, employee: &Employee, kind: &str, first: &str, last: &str) -> Absence {
        let absence = Absence::new(NewAbsence {
            company_id: employee.company_id(),
            employee_id: employee.id(),
            kind: Some(AbsenceKind::parse(kind).unwrap()),
            starts_on: Some(date(first)),
            ends_on: Some(date(last)),
        })
        .unwrap();
        self.store.add_absence(absence);
        absence
    }

    pub fn close_month(&self, employee: &Employee, month: &str) {
        let month = Month::parse(month).unwrap();
        let signed_on = month.next().first_day();
        self.store.add_closing(
            TimeSheetClosing::new(
                NewClosing {
                    company_id: self.company_id,
                    employee_id: employee.id(),
                    month,
                    signed_on: Some(signed_on),
                    closed_by: self.manager_user,
                },
                signed_on,
            )
            .unwrap(),
        );
    }

    pub fn close_month_at(&self, employee: &Employee, month: &str, closed_at: DateTime<Utc>) {
        let month = Month::parse(month).unwrap();
        self.store.add_closing(
            TimeSheetClosing::restore(TimeSheetClosingRecord {
                id: Uuid::now_v7(),
                company_id: self.company_id,
                employee_id: employee.id(),
                month: month.first_day(),
                signed_on: date_of(closed_at),
                closed_by: self.manager_user,
                created_at: closed_at,
                reopened_at: None,
                reopened_by: None,
                reopen_reason: None,
            })
            .unwrap(),
        );
    }

    pub fn held_punch(&self) -> (TimePunch, TimePunch) {
        let entrada = self.punch(&self.jose, at(date("2025-10-31"), "22:00"));
        self.close_month_at(&self.jose, "2025-10", at(date("2025-11-01"), "01:00"));
        let held = self.punch(&self.jose, at(date("2025-11-01"), "06:00"));
        (entrada, held)
    }
}

pub async fn sheet_of(
    world: &World,
    month: &str,
) -> crate::application::usecases::time_sheet::TimeSheetView {
    crate::application::usecases::time_sheet::get::GetTimeSheetUseCase::new(
        world.store.clone(),
        world.sources(),
    )
    .handle(
        &owner(world.company_id),
        crate::application::usecases::time_sheet::get::GetTimeSheetRequest {
            employee_id: world.jose.id(),
            month: month.to_string(),
        },
    )
    .await
    .unwrap()
    .data
}
