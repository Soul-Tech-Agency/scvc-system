use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::clock::Clock;
use crate::application::ports::finance_directory::{FinanceCategory, FinanceDirectory};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};
use crate::application::ports::ticket_directory::{InboundTotal, TicketDirectory};

#[derive(Default)]
pub struct FakeFinance {
    pub categories: Mutex<Vec<(Uuid, FinanceCategory)>>,
    pub expenses: Mutex<Vec<(Uuid, Uuid, NaiveDate, i64)>>,
    pub fees: Mutex<HashMap<Uuid, i64>>,
    pub payroll: Mutex<Vec<Uuid>>,
}

#[async_trait]
impl FinanceDirectory for FakeFinance {
    async fn categories(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<FinanceCategory>, UseCaseError> {
        Ok(self
            .categories
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, category)| *company == company_id && ids.contains(&category.id))
            .map(|(_, category)| category.clone())
            .collect())
    }

    async fn category_expenses(
        &self,
        company_id: Uuid,
        category_ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
        without_payroll: bool,
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        let payroll = self.payroll.lock().unwrap();
        let mut amounts: HashMap<Uuid, i64> = self
            .categories
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, category)| {
                *company == company_id
                    && category_ids.contains(&category.id)
                    && !(without_payroll && payroll.contains(&category.id))
            })
            .map(|(_, category)| (category.id, 0))
            .collect();
        for (_, category, date, amount) in self.expenses.lock().unwrap().iter() {
            if (from..=to).contains(date)
                && let Some(sum) = amounts.get_mut(category)
            {
                *sum += amount;
            }
        }
        Ok(amounts)
    }

    async fn drying_fee(&self, company_id: Uuid) -> Result<Option<i64>, UseCaseError> {
        Ok(self.fees.lock().unwrap().get(&company_id).copied())
    }
}

#[derive(Default)]
pub struct FakeTickets {
    pub totals: Mutex<Vec<(Uuid, NaiveDate, InboundTotal)>>,
}

#[async_trait]
impl TicketDirectory for FakeTickets {
    async fn inbound_totals(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<InboundTotal>, UseCaseError> {
        let mut totals: Vec<InboundTotal> = Vec::new();
        for (company, date, total) in self.totals.lock().unwrap().iter() {
            if *company != company_id || !(from..=to).contains(date) {
                continue;
            }
            match totals
                .iter_mut()
                .find(|sum| sum.product_id == total.product_id)
            {
                Some(sum) => {
                    sum.final_kg += total.final_kg;
                    sum.final_kg_with_moisture += total.final_kg_with_moisture;
                }
                None => totals.push(total.clone()),
            }
        }
        Ok(totals)
    }
}

#[derive(Default)]
pub struct FakeProducts {
    pub products: Mutex<Vec<(Uuid, CatalogProduct)>>,
}

#[async_trait]
impl ProductCatalog for FakeProducts {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CatalogProduct>, UseCaseError> {
        Ok(self
            .products
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, product)| *company == company_id && ids.contains(&product.id))
            .map(|(_, product)| product.clone())
            .collect())
    }
}

#[derive(Default)]
pub struct FakeMemberships {
    pub members: Mutex<Vec<(Uuid, Uuid, String)>>,
}

#[async_trait]
impl MembershipDirectory for FakeMemberships {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(self
            .members
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, user, _)| *company == company_id && user_ids.contains(user))
            .map(|(_, user, name)| (*user, name.clone()))
            .collect())
    }
}

pub struct FakeClock(pub Mutex<DateTime<Utc>>);

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}
