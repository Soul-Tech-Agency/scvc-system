use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::TicketStockKind;
use uuid::Uuid;

use crate::application::ports::closed_harvests::HarvestRef;
use crate::application::ports::harvest_catalog::{
    HarvestCatalog, LoadBalance, MovedStock, TicketLoad,
};

#[derive(Default)]
pub struct FakeHarvestCatalog {
    harvests: HashMap<(Uuid, Uuid), String>,
    by_date: Mutex<Option<Option<Uuid>>>,
    balances: HashMap<(Uuid, Uuid, Option<Uuid>), i64>,
    applied: HashSet<Uuid>,
    balance_reads: Mutex<usize>,
    moved: HashMap<(Uuid, Uuid), MovedStock>,
}

impl FakeHarvestCatalog {
    pub fn with(mut self, company_id: Uuid, harvest_id: Uuid, name: &str) -> Self {
        self.harvests
            .insert((company_id, harvest_id), name.to_string());
        self
    }

    pub fn answer_dates_with(&self, harvest: Option<Option<Uuid>>) {
        *self.by_date.lock().unwrap() = harvest;
    }

    pub fn holding(
        mut self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        grams: i64,
    ) -> Self {
        self.balances
            .insert((company_id, product_id, owner_id), grams);
        self
    }

    pub fn moving(mut self, company_id: Uuid, movement_id: Uuid, moved: MovedStock) -> Self {
        self.moved.insert((company_id, movement_id), moved);
        self
    }

    /// The company's own stock of the product leaves only to a buyer.
    pub fn applying(mut self, product_id: Uuid) -> Self {
        self.applied.insert(product_id);
        self
    }

    pub fn balance_reads(&self) -> usize {
        *self.balance_reads.lock().unwrap()
    }
}

#[async_trait]
impl HarvestCatalog for FakeHarvestCatalog {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.harvests.contains_key(&(company_id, harvest_id)))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.harvests
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }

    async fn harvest_at(
        &self,
        _company_id: Uuid,
        _product_id: Uuid,
        _at: DateTime<Utc>,
    ) -> Result<Option<Option<Uuid>>, UseCaseError> {
        Ok(*self.by_date.lock().unwrap())
    }

    async fn balances(
        &self,
        company_id: Uuid,
        loads: &[TicketLoad],
    ) -> Result<HashMap<Uuid, LoadBalance>, UseCaseError> {
        *self.balance_reads.lock().unwrap() += 1;
        let harvests = self
            .harvests
            .iter()
            .filter(|((company, _), _)| *company == company_id)
            .map(|((_, id), name)| {
                Some(HarvestRef {
                    id: *id,
                    name: name.clone(),
                })
            });
        let harvests: Vec<_> = std::iter::once(None).chain(harvests).collect();
        Ok(loads
            .iter()
            .filter_map(|load| {
                let key = (company_id, load.product_id, load.owner_id);
                let balance = LoadBalance {
                    quantity_grams: *self.balances.get(&key)?,
                    may_go_negative: load.owner_id.is_some(),
                    application_required: self.applied.contains(&load.product_id)
                        && load.kind == TicketStockKind::Exit
                        && load.owner_id.is_none()
                        && load.counterparty_id.is_none(),
                    harvests: harvests.clone(),
                };
                Some((load.ticket_id, balance))
            })
            .collect())
    }

    async fn moved(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, MovedStock>, UseCaseError> {
        Ok(movement_ids
            .iter()
            .filter_map(|id| Some((*id, *self.moved.get(&(company_id, *id))?)))
            .collect())
    }
}
