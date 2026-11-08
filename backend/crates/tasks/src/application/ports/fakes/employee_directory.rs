use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::employee_directory::{
    CurrentEmployee, EmployeeDirectory, EmployeePerson,
};

#[derive(Debug, Clone)]
struct Record {
    user_id: Option<Uuid>,
    admitted_on: NaiveDate,
    terminated_on: Option<NaiveDate>,
    removed: bool,
}

impl Record {
    fn current(&self, today: NaiveDate) -> bool {
        !self.removed
            && self.admitted_on <= today
            && self
                .terminated_on
                .is_none_or(|terminated| terminated >= today)
    }
}

#[derive(Debug, Clone, Default)]
struct Partner {
    name: Option<String>,
    records: Vec<Record>,
}

#[derive(Default)]
pub struct FakeEmployeeDirectory {
    partners: Mutex<HashMap<(Uuid, Uuid), Partner>>,
}

impl FakeEmployeeDirectory {
    pub fn hire(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        name: &str,
        admitted_on: NaiveDate,
        user_id: Option<Uuid>,
    ) {
        let mut partners = self.partners.lock().unwrap();
        let partner = partners.entry((company_id, partner_id)).or_default();
        partner.name = Some(name.to_string());
        partner.records.push(Record {
            user_id,
            admitted_on,
            terminated_on: None,
            removed: false,
        });
    }

    fn last_record(&self, company_id: Uuid, partner_id: Uuid, change: impl FnOnce(&mut Record)) {
        if let Some(record) = self
            .partners
            .lock()
            .unwrap()
            .get_mut(&(company_id, partner_id))
            .and_then(|partner| partner.records.last_mut())
        {
            change(record);
        }
    }

    pub fn link(&self, company_id: Uuid, partner_id: Uuid, user_id: Option<Uuid>) {
        self.last_record(company_id, partner_id, |record| record.user_id = user_id);
    }

    pub fn terminate(&self, company_id: Uuid, partner_id: Uuid, on: NaiveDate) {
        self.last_record(company_id, partner_id, |record| {
            record.terminated_on = Some(on)
        });
    }

    pub fn remove(&self, company_id: Uuid, partner_id: Uuid) {
        self.last_record(company_id, partner_id, |record| record.removed = true);
    }

    pub fn purge(&self, company_id: Uuid, partner_id: Uuid) {
        if let Some(partner) = self
            .partners
            .lock()
            .unwrap()
            .get_mut(&(company_id, partner_id))
        {
            partner.name = None;
            for record in &mut partner.records {
                record.removed = true;
            }
        }
    }

    fn person(partner: &Partner, today: NaiveDate) -> EmployeePerson {
        let current = partner
            .records
            .iter()
            .filter(|record| record.current(today))
            .max_by_key(|record| record.admitted_on);
        EmployeePerson {
            name: partner.name.clone(),
            current: current.is_some(),
            user_id: current.and_then(|record| record.user_id),
        }
    }
}

#[async_trait]
impl EmployeeDirectory for FakeEmployeeDirectory {
    async fn current(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<CurrentEmployee>, UseCaseError> {
        let partners = self.partners.lock().unwrap();
        let mut current: Vec<CurrentEmployee> = partners
            .iter()
            .filter(|((company, _), _)| *company == company_id)
            .filter_map(|((_, partner_id), partner)| {
                let person = Self::person(partner, today);
                person.current.then_some(CurrentEmployee {
                    partner_id: *partner_id,
                    user_id: person.user_id,
                    name: person.name,
                })
            })
            .collect();
        current.sort_by_key(|employee| employee.partner_id);
        Ok(current)
    }

    async fn people(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashMap<Uuid, EmployeePerson>, UseCaseError> {
        let partners = self.partners.lock().unwrap();
        Ok(partner_ids
            .iter()
            .filter_map(|id| {
                partners
                    .get(&(company_id, *id))
                    .map(|partner| (*id, Self::person(partner, today)))
            })
            .collect())
    }

    async fn partners_of_users(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError> {
        let partners = self.partners.lock().unwrap();
        Ok(partners
            .iter()
            .filter(|((company, _), _)| *company == company_id)
            .filter_map(|((_, partner_id), partner)| {
                Self::person(partner, today)
                    .user_id
                    .filter(|user_id| user_ids.contains(user_id))
                    .map(|user_id| (user_id, *partner_id))
            })
            .collect())
    }
}
