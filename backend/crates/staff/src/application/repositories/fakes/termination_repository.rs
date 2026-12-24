use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EmployeeTerminated, EventEnvelope};
use shared_kernel::{Actor, RepositoryError};
use uuid::Uuid;

use super::store::FakeStore;
use crate::application::repositories::traits::termination_repository::TerminationRepository;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::calendar::date_of;

impl FakeStore {
    fn unpublished_terminations(&self, today: NaiveDate) -> Vec<Employee> {
        let published = self.published_terminations.lock().unwrap();
        let employees = self.employees();
        employees
            .iter()
            .filter(|employee| employee.termination_in_effect(today))
            .filter(|employee| !employee.rehired_with_the_account(&employees))
            .filter(|employee| !published.contains(&employee.id()))
            .cloned()
            .collect()
    }

    pub(super) fn forget_changed_termination(&self, before: &Employee, after: &Employee) {
        if before.terminated_on() != after.terminated_on() {
            self.published_terminations
                .lock()
                .unwrap()
                .remove(&after.id());
        }
    }

    pub(super) fn publish_termination(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> bool {
        let Some(employee) = self
            .unpublished_terminations(date_of(now))
            .into_iter()
            .find(|employee| employee.id() == employee_id && employee.company_id() == company_id)
        else {
            return false;
        };
        self.published_terminations
            .lock()
            .unwrap()
            .insert(employee_id);
        self.publish(&[EventEnvelope::new(
            origin,
            &EmployeeTerminated {
                company_id,
                employee_id,
                user_id: employee.user_id(),
                terminated_on: employee.terminated_on().unwrap(),
            },
        )]);
        true
    }
}

#[async_trait]
impl TerminationRepository for FakeStore {
    async fn companies(&self, today: NaiveDate) -> Result<Vec<Uuid>, RepositoryError> {
        let mut companies: Vec<Uuid> = self
            .unpublished_terminations(today)
            .iter()
            .map(Employee::company_id)
            .collect();
        companies.sort();
        companies.dedup();
        Ok(companies)
    }

    async fn unpublished(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(self
            .unpublished_terminations(today)
            .iter()
            .filter(|employee| employee.company_id() == company_id)
            .map(Employee::id)
            .collect())
    }

    async fn publish(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.publish_termination(company_id, employee_id, origin, now))
    }

    async fn record_run(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.record(action);
        Ok(())
    }
}
