use crate::enterprise::services::salary_ledger::LedgerCommand;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, RepositoryError};
use uuid::Uuid;

use super::store::FakeStore;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};

#[async_trait]
impl CompanyDataRepository for FakeStore {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError> {
        Ok(CompanyDataCounts {
            employees: self
                .employees()
                .iter()
                .filter(|employee| employee.company_id() == company_id)
                .count() as i64,
            time_punches: self
                .punches()
                .iter()
                .filter(|punch| punch.company_id() == company_id)
                .count() as i64,
            time_punch_adjustments: self
                .adjustments()
                .iter()
                .filter(|adjustment| adjustment.company_id() == company_id)
                .count() as i64,
            time_sheet_closings: self
                .closings()
                .iter()
                .filter(|closing| closing.company_id() == company_id)
                .count() as i64,
            employee_salaries: self
                .employees()
                .iter()
                .filter(|employee| {
                    employee.company_id() == company_id && employee.salary().is_some()
                })
                .count() as i64,
            time_clock_invitations: 0,
            work_schedules: self
                .schedules()
                .iter()
                .filter(|schedule| schedule.company_id() == company_id)
                .count() as i64,
            absences: self
                .absences()
                .iter()
                .filter(|absence| absence.company_id() == company_id)
                .count() as i64,
            salary_launches: self
                .launches()
                .iter()
                .filter(|launch| launch.company_id() == company_id)
                .count() as i64,
            write_idempotency: self
                .attempts
                .lock()
                .unwrap()
                .iter()
                .filter(|(attempt, _)| attempt.company_id == company_id)
                .count() as i64,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        self.adjustments
            .lock()
            .unwrap()
            .retain(|adjustment| adjustment.company_id() != company_id);
        self.attempts
            .lock()
            .unwrap()
            .retain(|(attempt, _)| attempt.company_id != company_id);
        self.punches
            .lock()
            .unwrap()
            .retain(|punch| punch.company_id() != company_id);
        self.closings
            .lock()
            .unwrap()
            .retain(|closing| closing.company_id() != company_id);
        self.schedules
            .lock()
            .unwrap()
            .retain(|schedule| schedule.company_id() != company_id);
        self.absences
            .lock()
            .unwrap()
            .retain(|absence| absence.company_id() != company_id);
        self.launches
            .lock()
            .unwrap()
            .retain(|launch| launch.company_id() != company_id);
        self.employees
            .lock()
            .unwrap()
            .retain(|employee| employee.company_id() != company_id);
        self.record(action);
        Ok(true)
    }

    async fn count_partner_employees(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(self
            .employees()
            .iter()
            .filter(|employee| {
                employee.company_id() == company_id && employee.partner_id() == partner_id
            })
            .count() as i64)
    }

    async fn clear_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        let of_partner: Vec<_> = self
            .employees()
            .into_iter()
            .filter(|employee| {
                employee.company_id() == company_id && employee.partner_id() == partner_id
            })
            .collect();
        for employee in &of_partner {
            self.run(employee, &[], &LedgerCommand::Remove, origin, now)
                .map_err(super::salary_ledger_repository::into_repository)?;
        }
        for employee in self.employees.lock().unwrap().iter_mut() {
            if employee.company_id() == company_id && employee.partner_id() == partner_id {
                employee.clear_personal_texts();
                employee.set_salary(None);
            }
        }
        self.record(action);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.first_entry(inbox);
        Ok(())
    }
}
