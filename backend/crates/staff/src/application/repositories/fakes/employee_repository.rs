use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::store::{FakeStore, conflict, paginate};
use crate::application::repositories::traits::employee_repository::{
    EmployeeFilter, EmployeeRepository, StatusFilter,
};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::employment_kind::EmploymentStatus;

pub(super) fn clashes(stored: &Employee, employee: &Employee) -> bool {
    stored.id() != employee.id()
        && stored.company_id() == employee.company_id()
        && stored.holds_uniqueness()
        && employee.holds_uniqueness()
        && (stored.partner_id() == employee.partner_id()
            || (stored.user_id().is_some() && stored.user_id() == employee.user_id()))
}

#[async_trait]
impl EmployeeRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, RepositoryError> {
        Ok(EmployeeRepository::find_any(self, company_id, id)
            .await?
            .filter(|employee| !employee.is_removed()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, RepositoryError> {
        Ok(self
            .employee(id)
            .filter(|employee| employee.company_id() == company_id))
    }

    async fn find_current_by_user(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        today: NaiveDate,
    ) -> Result<Option<Employee>, RepositoryError> {
        let mut found: Vec<Employee> = self
            .employees()
            .into_iter()
            .filter(|employee| {
                employee.company_id() == company_id
                    && employee.user_id() == Some(user_id)
                    && employee.is_current_on(today)
            })
            .collect();
        found.sort_by_key(|employee| (employee.admitted_on(), employee.id()));
        Ok(found.pop())
    }

    async fn find_upcoming_by_user(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        today: NaiveDate,
    ) -> Result<Option<Employee>, RepositoryError> {
        Ok(self
            .employees()
            .into_iter()
            .filter(|employee| {
                employee.company_id() == company_id
                    && employee.user_id() == Some(user_id)
                    && !employee.is_removed()
                    && employee.admitted_on() > today
            })
            .min_by_key(|employee| (employee.admitted_on(), employee.id())))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &EmployeeFilter,
        page: &PageRequest,
    ) -> Result<Page<Employee>, RepositoryError> {
        let mut employees: Vec<Employee> = self
            .employees()
            .into_iter()
            .filter(|employee| employee.company_id() == company_id && !employee.is_removed())
            .filter(|employee| match filter.status {
                StatusFilter::Active => employee.status(filter.today) == EmploymentStatus::Active,
                StatusFilter::Terminated => {
                    employee.status(filter.today) == EmploymentStatus::Terminated
                }
                StatusFilter::All => true,
            })
            .filter(|employee| filter.kind.is_none_or(|kind| employee.kind() == kind))
            .filter(|employee| {
                filter
                    .partner_id
                    .is_none_or(|partner_id| employee.partner_id() == partner_id)
            })
            .collect();
        employees.sort_by_key(|employee| (employee.admitted_on(), employee.id()));
        employees.reverse();
        Ok(paginate(employees, page))
    }

    async fn all(&self, company_id: Uuid) -> Result<Vec<Employee>, RepositoryError> {
        Ok(self
            .employees()
            .into_iter()
            .filter(|employee| employee.company_id() == company_id && !employee.is_removed())
            .collect())
    }

    async fn of_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<Employee>, RepositoryError> {
        Ok(EmployeeRepository::all(self, company_id)
            .await?
            .into_iter()
            .filter(|employee| employee.partner_id() == partner_id)
            .collect())
    }

    async fn account_in_use(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        except: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.employees().iter().any(|employee| {
            employee.company_id() == company_id
                && employee.id() != except
                && employee.user_id() == Some(user_id)
                && employee.holds_uniqueness()
        }))
    }

    async fn keeping_access(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let employees = self.employees();
        Ok(employees
            .iter()
            .filter(|employee| employee.company_id() == company_id && ids.contains(&employee.id()))
            .filter(|employee| employee.keeps_the_access(&employees, today))
            .map(Employee::id)
            .collect())
    }

    #[cfg(test)]
    async fn register(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut employees = self.employees.lock().unwrap();
        if employees
            .iter()
            .any(|stored| stored.id() == employee.id() || clashes(stored, employee))
        {
            return Err(conflict("staff.employees"));
        }
        employees.push(employee.clone());
        drop(employees);
        self.record(action);
        Ok(())
    }

    #[cfg(test)]
    async fn save(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut employees = self.employees.lock().unwrap();
        if employees.iter().any(|stored| clashes(stored, employee)) {
            return Err(conflict("staff.employees"));
        }
        let Some(index) = employees.iter().position(|stored| {
            stored.id() == employee.id()
                && stored.company_id() == employee.company_id()
                && stored.version() == employee.version()
        }) else {
            return Err(conflict("staff.employees"));
        };
        let mut saved = employee.clone();
        saved.mark_saved();
        employees[index] = saved;
        drop(employees);
        self.record(action);
        Ok(())
    }

    async fn purge(
        &self,
        employee: &Employee,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if self
            .punches()
            .iter()
            .any(|punch| punch.employee_id() == employee.id())
        {
            return Err(conflict("time_punches_employee_id_fkey"));
        }
        self.employees
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != employee.id());
        self.closings
            .lock()
            .unwrap()
            .retain(|closing| closing.employee_id() != employee.id());
        self.launches
            .lock()
            .unwrap()
            .retain(|launch| launch.employee_id() != employee.id());
        self.record(action);
        Ok(())
    }
}
