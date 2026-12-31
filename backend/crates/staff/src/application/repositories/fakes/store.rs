use std::collections::HashSet;
use std::sync::Mutex;

use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::Attempt;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::work_schedule_repository::OwnExpectedChange;
use crate::enterprise::entities::absence::Absence;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::entities::time_punch_adjustment::TimePunchAdjustment;
use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary_history::SalaryHistory;
use crate::enterprise::value_objects::salary_stops::SalaryStops;

#[derive(Default)]
pub struct FakeStore {
    pub(super) employees: Mutex<Vec<Employee>>,
    pub(super) punches: Mutex<Vec<TimePunch>>,
    pub(super) adjustments: Mutex<Vec<TimePunchAdjustment>>,
    pub(super) attempts: Mutex<Vec<(Attempt, Uuid)>>,
    pub(super) closings: Mutex<Vec<TimeSheetClosing>>,
    pub(super) schedules: Mutex<Vec<WorkSchedule>>,
    pub(super) absences: Mutex<Vec<Absence>>,
    /// By company and employee.
    pub(super) expected_changes: Mutex<Vec<(Uuid, Uuid, OwnExpectedChange)>>,
    pub(super) launches: Mutex<Vec<SalaryLaunch>>,
    pub(super) histories: Mutex<std::collections::HashMap<Uuid, SalaryHistory>>,
    pub(super) stops: Mutex<std::collections::HashMap<Uuid, SalaryStops>>,
    pub(super) published_terminations: Mutex<HashSet<Uuid>>,
    pub(super) events: Mutex<Vec<EventEnvelope>>,
    pub(super) unreadable_company: Mutex<Option<Uuid>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

pub(super) fn paginate<T>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let offset = usize::try_from(page.offset()).unwrap();
    let limit = usize::try_from(page.limit()).unwrap();
    Page {
        items: items.into_iter().skip(offset).take(limit).collect(),
        total,
    }
}

pub(super) fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(table.to_string())
}

impl FakeStore {
    pub fn with_employee(self, employee: Employee) -> Self {
        self.employees.lock().unwrap().push(employee);
        self
    }

    pub fn add_employee(&self, employee: Employee) {
        self.employees.lock().unwrap().push(employee);
    }

    /// The list of this company's employees to launch answers an error from now on.
    pub fn fail_employees_of(&self, company_id: Uuid) {
        *self.unreadable_company.lock().unwrap() = Some(company_id);
    }

    pub fn add_punch(&self, punch: TimePunch) {
        self.punches.lock().unwrap().push(punch);
    }

    pub fn add_adjustment(&self, adjustment: TimePunchAdjustment) {
        self.adjustments.lock().unwrap().push(adjustment);
    }

    pub fn add_closing(&self, closing: TimeSheetClosing) {
        self.closings.lock().unwrap().push(closing);
    }

    pub fn add_schedule(&self, schedule: WorkSchedule) {
        self.schedules.lock().unwrap().push(schedule);
    }

    pub fn add_absence(&self, absence: Absence) {
        self.absences.lock().unwrap().push(absence);
    }

    /// In place of the last change of the same schedule or absence.
    pub fn add_expected_change(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        change: OwnExpectedChange,
    ) {
        let mut changes = self.expected_changes.lock().unwrap();
        changes.retain(|(_, employee, old)| {
            *employee != employee_id
                || (old.starts_on, old.ends_on) != (change.starts_on, change.ends_on)
        });
        changes.push((company_id, employee_id, change));
    }

    pub fn update_employee(&self, id: Uuid, change: impl FnOnce(&mut Employee)) {
        let mut employees = self.employees.lock().unwrap();
        let employee = employees
            .iter_mut()
            .find(|employee| employee.id() == id)
            .unwrap();
        change(employee);
    }

    pub fn update_closing(&self, index: usize, change: impl FnOnce(&mut TimeSheetClosing)) {
        let mut closings = self.closings.lock().unwrap();
        change(&mut closings[index]);
    }

    pub fn update_punch(&self, id: Uuid, change: impl FnOnce(&mut TimePunch)) {
        let mut punches = self.punches.lock().unwrap();
        let punch = punches.iter_mut().find(|punch| punch.id() == id).unwrap();
        change(punch);
    }

    pub fn employee(&self, id: Uuid) -> Option<Employee> {
        self.employees
            .lock()
            .unwrap()
            .iter()
            .find(|employee| employee.id() == id)
            .cloned()
    }

    pub fn employees(&self) -> Vec<Employee> {
        self.employees.lock().unwrap().clone()
    }

    pub fn punch(&self, id: Uuid) -> Option<TimePunch> {
        self.punches
            .lock()
            .unwrap()
            .iter()
            .find(|punch| punch.id() == id)
            .cloned()
    }

    pub fn punches(&self) -> Vec<TimePunch> {
        self.punches.lock().unwrap().clone()
    }

    pub fn adjustments(&self) -> Vec<TimePunchAdjustment> {
        self.adjustments.lock().unwrap().clone()
    }

    pub fn closings(&self) -> Vec<TimeSheetClosing> {
        self.closings.lock().unwrap().clone()
    }

    pub fn schedules(&self) -> Vec<WorkSchedule> {
        self.schedules.lock().unwrap().clone()
    }

    pub fn absences(&self) -> Vec<Absence> {
        self.absences.lock().unwrap().clone()
    }

    pub fn update_launch(&self, id: Uuid, change: impl FnOnce(&mut SalaryLaunch)) {
        let mut launches = self.launches.lock().unwrap();
        change(launches.iter_mut().find(|row| row.id() == id).unwrap());
    }

    pub fn launches(&self) -> Vec<SalaryLaunch> {
        let mut launches = self.launches.lock().unwrap().clone();
        launches.sort_by_key(|launch| (launch.due_month(), launch.created_at(), launch.id()));
        launches
    }

    /// Every domain event enqueued (audit records apart).
    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn events_of(&self, event_type: &str) -> Vec<EventEnvelope> {
        self.events()
            .into_iter()
            .filter(|event| event.event_type == event_type)
            .collect()
    }

    pub(super) fn publish(&self, events: &[EventEnvelope]) {
        self.events.lock().unwrap().extend_from_slice(events);
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub(super) fn record(&self, action: &ActionPerformed) {
        self.actions.lock().unwrap().push(action.clone());
    }

    pub(super) fn first_entry(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }

    pub(super) fn employee_is_live(&self, company_id: Uuid, employee_id: Uuid) -> bool {
        self.employees.lock().unwrap().iter().any(|employee| {
            employee.id() == employee_id
                && employee.company_id() == company_id
                && !employee.is_removed()
        })
    }

    pub(super) fn open_months(&self, employee_id: Uuid) -> Vec<Month> {
        let mut months: Vec<Month> = self
            .closings
            .lock()
            .unwrap()
            .iter()
            .filter(|closing| closing.employee_id() == employee_id && !closing.is_reopened())
            .map(TimeSheetClosing::month)
            .collect();
        months.sort();
        months
    }
}
