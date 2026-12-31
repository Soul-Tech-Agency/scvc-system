use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, DomainError, Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::employee_repository::clashes;
use super::store::{FakeStore, conflict, paginate};
use crate::application::repositories::traits::salary_ledger_repository::{
    LedgerSummary, LedgerWrite, SalaryLedgerRepository,
};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_ledger::{LedgerCommand, LedgerEffects, decide};
use crate::enterprise::value_objects::expected_hours::keep_closed_months;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary_history::SalaryHistory;
use crate::enterprise::value_objects::salary_stops::SalaryStops;

fn open_for_retry(launch: &SalaryLaunch) -> bool {
    matches!(
        launch.status(),
        crate::enterprise::entities::salary_launch::SalaryLaunchStatus::Requested
            | crate::enterprise::entities::salary_launch::SalaryLaunchStatus::Rejected
            | crate::enterprise::entities::salary_launch::SalaryLaunchStatus::Withdrawing
    ) || launch.is_held()
}

pub(super) fn into_repository(error: UseCaseError) -> RepositoryError {
    match error {
        UseCaseError::Repository(error) => error,
        other => RepositoryError::Unexpected(Box::new(other)),
    }
}

impl FakeStore {
    pub fn history_of(&self, employee_id: Uuid) -> SalaryHistory {
        self.histories
            .lock()
            .unwrap()
            .get(&employee_id)
            .cloned()
            .unwrap_or_default()
    }

    fn stops_of(&self, employee_id: Uuid) -> SalaryStops {
        self.stops
            .lock()
            .unwrap()
            .get(&employee_id)
            .cloned()
            .unwrap_or_default()
    }

    fn rows_of(&self, employee_id: Uuid) -> Vec<SalaryLaunch> {
        self.launches()
            .into_iter()
            .filter(|launch| launch.employee_id() == employee_id)
            .collect()
    }

    fn other_records(&self, employee: &Employee) -> Vec<Employee> {
        self.employees()
            .into_iter()
            .filter(|stored| {
                stored.id() != employee.id()
                    && stored.company_id() == employee.company_id()
                    && stored.partner_id() == employee.partner_id()
            })
            .collect()
    }

    fn check_closed_months(
        &self,
        stored: &Employee,
        employee: &Employee,
    ) -> Result<(), DomainError> {
        let mut schedules = self.schedules();
        schedules.retain(|schedule| schedule.employee_id() == employee.id());
        let mut absences = self.absences();
        absences.retain(|absence| absence.employee_id() == employee.id());
        keep_closed_months(
            stored,
            employee,
            &schedules,
            &absences,
            &self.open_months(employee.id()),
        )
    }

    pub(super) fn run(
        &self,
        employee: &Employee,
        actions: &[ActionPerformed],
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<LedgerEffects, UseCaseError> {
        let history = self.history_of(employee.id());
        let mut rows = self.rows_of(employee.id());
        for other in self.other_records(employee) {
            rows.extend(self.rows_of(other.id()));
        }
        let effects = decide(
            employee,
            &rows,
            &history,
            &self.stops_of(employee.id()),
            command,
            origin,
            now,
        )?;
        if let Some(changed) = &effects.history {
            self.histories
                .lock()
                .unwrap()
                .insert(employee.id(), changed.clone());
        }
        if let Some(changed) = &effects.stops {
            self.stops
                .lock()
                .unwrap()
                .insert(employee.id(), changed.clone());
        }
        let mut launches = self.launches.lock().unwrap();
        for launch in &effects.inserted {
            if launches.iter().any(|stored| {
                stored.company_id() == launch.company_id()
                    && stored.employee_id() == launch.employee_id()
                    && stored.due_month() == launch.due_month()
                    && stored.holds_the_month()
            }) {
                return Err(conflict("salary_launches_month_key").into());
            }
        }
        for changed in &effects.changed {
            let Some(stored) = launches.iter_mut().find(|stored| {
                stored.id() == changed.id()
                    && stored.company_id() == changed.company_id()
                    && stored.version() == changed.version()
            }) else {
                return Err(conflict("staff.salary_launches").into());
            };
            *stored = changed.clone();
            stored.mark_saved();
        }
        launches.extend(effects.inserted.iter().cloned());
        drop(launches);
        for action in actions.iter().chain(&effects.actions) {
            self.record(action);
        }
        self.publish(&effects.events);
        Ok(effects)
    }
}

#[async_trait]
impl SalaryLedgerRepository for FakeStore {
    async fn register(
        &self,
        employee: &Employee,
        actions: &[ActionPerformed],
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<LedgerEffects, UseCaseError> {
        {
            let mut employees = self.employees.lock().unwrap();
            if employees
                .iter()
                .any(|stored| stored.id() == employee.id() || clashes(stored, employee))
            {
                return Err(conflict("staff.employees").into());
            }
            employees.push(employee.clone());
        }
        self.run(employee, actions, command, origin, now)
    }

    async fn save(
        &self,
        employee: &Employee,
        actions: &[ActionPerformed],
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<LedgerEffects, UseCaseError> {
        let (saved, previous) = {
            let mut employees = self.employees.lock().unwrap();
            if employees.iter().any(|stored| clashes(stored, employee)) {
                return Err(conflict("staff.employees").into());
            }
            let Some(index) = employees.iter().position(|stored| {
                stored.id() == employee.id()
                    && stored.company_id() == employee.company_id()
                    && stored.version() == employee.version()
            }) else {
                return Err(conflict("staff.employees").into());
            };
            self.check_closed_months(&employees[index], employee)?;
            let mut saved = employee.clone();
            saved.mark_saved();
            let previous = std::mem::replace(&mut employees[index], saved.clone());
            (saved, previous)
        };
        // The real save is one transaction: a refused command leaves the employee as it was.
        let outcome = self.run(&saved, actions, command, origin, now);
        if outcome.is_err() {
            let mut employees = self.employees.lock().unwrap();
            if let Some(slot) = employees
                .iter_mut()
                .find(|stored| stored.id() == previous.id())
            {
                *slot = previous;
            }
        } else {
            self.forget_changed_termination(&previous, &saved);
            self.publish_termination(saved.company_id(), saved.id(), origin, now);
        }
        outcome
    }

    async fn change_kind(
        &self,
        ended: LedgerWrite<'_>,
        started: LedgerWrite<'_>,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<(LedgerEffects, LedgerEffects), UseCaseError> {
        let before = self.employees.lock().unwrap().clone();
        let saved = {
            let mut employees = self.employees.lock().unwrap();
            let Some(stored) = employees.iter_mut().find(|stored| {
                stored.id() == ended.employee.id()
                    && stored.company_id() == ended.employee.company_id()
                    && stored.version() == ended.employee.version()
            }) else {
                return Err(conflict("staff.employees").into());
            };
            self.check_closed_months(stored, ended.employee)?;
            *stored = ended.employee.clone();
            stored.mark_saved();
            let saved = stored.clone();
            if employees
                .iter()
                .any(|stored| clashes(stored, started.employee))
            {
                *employees = before;
                return Err(conflict("staff.employees").into());
            }
            employees.push(started.employee.clone());
            saved
        };
        let outcome = self
            .run(&saved, ended.actions, ended.command, origin, now)
            .and_then(|withdrawn| {
                self.run(
                    started.employee,
                    started.actions,
                    started.command,
                    origin,
                    now,
                )
                .map(|launched| (withdrawn, launched))
            });
        if outcome.is_err() {
            *self.employees.lock().unwrap() = before;
        } else {
            self.publish_termination(saved.company_id(), saved.id(), origin, now);
        }
        outcome
    }

    async fn apply(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<Option<LedgerEffects>, RepositoryError> {
        let Some(employee) = self
            .employee(employee_id)
            .filter(|employee| employee.company_id() == company_id)
        else {
            return Ok(None);
        };
        self.run(&employee, &[], command, origin, now)
            .map(Some)
            .map_err(into_repository)
    }

    async fn answer(
        &self,
        company_id: Uuid,
        command: &LedgerCommand,
        origin: &Actor,
        now: DateTime<Utc>,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        let Some(launch) = self.launches().into_iter().find(|launch| {
            Some(launch.id()) == command.launch_id() && launch.company_id() == company_id
        }) else {
            return Ok(false);
        };
        let Some(employee) = self
            .employee(launch.employee_id())
            .filter(|employee| employee.company_id() == company_id)
        else {
            return Ok(false);
        };
        let effects = self
            .run(&employee, &[], command, origin, now)
            .map_err(into_repository)?;
        for other in self.other_records(&employee) {
            self.run(&other, &[], &LedgerCommand::AskWaiting, origin, now)
                .map_err(into_repository)?;
        }
        Ok(!effects.is_empty())
    }

    async fn find_launch(
        &self,
        company_id: Uuid,
        launch_id: Uuid,
    ) -> Result<Option<SalaryLaunch>, RepositoryError> {
        Ok(self
            .launches()
            .into_iter()
            .find(|launch| launch.id() == launch_id && launch.company_id() == company_id))
    }

    async fn launched(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        from: Month,
    ) -> Result<Vec<SalaryLaunch>, RepositoryError> {
        let mut rows: Vec<SalaryLaunch> = self
            .rows_of(employee_id)
            .into_iter()
            .filter(|launch| {
                launch.company_id() == company_id
                    && launch.due_month() >= from
                    && launch.status()
                        == crate::enterprise::entities::salary_launch::SalaryLaunchStatus::Launched
            })
            .collect();
        rows.sort_by_key(SalaryLaunch::due_month);
        Ok(rows)
    }

    async fn launches(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<SalaryLaunch>, RepositoryError> {
        let mut rows: Vec<SalaryLaunch> = self
            .rows_of(employee_id)
            .into_iter()
            .filter(|launch| launch.company_id() == company_id)
            .collect();
        rows.reverse();
        Ok(paginate(rows, page))
    }

    async fn stops(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SalaryStops, RepositoryError> {
        Ok(
            if self
                .employee(employee_id)
                .is_some_and(|employee| employee.company_id() == company_id)
            {
                self.stops_of(employee_id)
            } else {
                SalaryStops::default()
            },
        )
    }

    async fn held_months(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Vec<Month>, RepositoryError> {
        Ok(self
            .rows_of(employee_id)
            .into_iter()
            .filter(|launch| launch.company_id() == company_id && launch.holds_the_month())
            .map(|launch| launch.due_month())
            .collect())
    }

    async fn summary(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<LedgerSummary, RepositoryError> {
        let rows: Vec<SalaryLaunch> = self
            .rows_of(employee_id)
            .into_iter()
            .filter(|launch| launch.company_id() == company_id)
            .collect();
        Ok(LedgerSummary {
            rows: rows.len() as i64,
            blocking: rows
                .iter()
                .filter(|launch| launch.status().blocks_purge())
                .count() as i64,
        })
    }

    async fn companies(&self) -> Result<Vec<Uuid>, RepositoryError> {
        let mut companies: Vec<Uuid> = self
            .employees()
            .iter()
            .filter(|employee| employee.salary().is_some())
            .map(Employee::company_id)
            .chain(
                self.launches()
                    .iter()
                    .filter(|launch| open_for_retry(launch))
                    .map(SalaryLaunch::company_id),
            )
            .collect();
        companies.sort();
        companies.dedup();
        Ok(companies)
    }

    async fn employees_to_launch(
        &self,
        company_id: Uuid,
        current_month: Month,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        if *self.unreadable_company.lock().unwrap() == Some(company_id) {
            return Err(RepositoryError::Unexpected("the read failed".into()));
        }
        let mut ids: Vec<Uuid> = self
            .employees()
            .iter()
            .filter(|employee| {
                employee.company_id() == company_id
                    && employee.salary().is_some()
                    && !employee.is_removed()
                    && employee
                        .terminated_on()
                        .is_none_or(|day| day >= current_month.previous().first_day())
            })
            .map(Employee::id)
            .chain(
                self.launches()
                    .iter()
                    .filter(|launch| launch.company_id() == company_id && open_for_retry(launch))
                    .map(SalaryLaunch::employee_id),
            )
            .collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    async fn record_run(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.record(action);
        Ok(())
    }
}
