use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::harvest_catalog::HarvestCatalog;
use super::partner_directory::PartnerDirectory;
use super::product_catalog::{CatalogProduct, ProductCatalog};
use super::stock_directory::StockDirectory;
use super::ticket_directory::{TicketDirectory, TicketInfo};
use crate::FinancePorts;

#[derive(Default)]
pub(crate) struct Directory {
    pub(crate) partners: HashSet<(Uuid, Uuid)>,
    pub(crate) products: HashMap<(Uuid, Uuid), CatalogProduct>,
    pub(crate) tickets: HashMap<(Uuid, Uuid), TicketInfo>,
    pub(crate) harvests: HashMap<(Uuid, Uuid), String>,
    pub(crate) stock: HashMap<(Uuid, Uuid, Option<Uuid>, Option<Uuid>), i64>,
    pub(crate) product_lookups: Vec<Vec<Uuid>>,
}

#[derive(Default)]
pub(crate) struct FakePorts {
    state: Mutex<Directory>,
}

impl FakePorts {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, Directory> {
        self.state.lock().unwrap()
    }

    pub(crate) fn ports(self: &Arc<Self>) -> FinancePorts {
        FinancePorts {
            partners: self.clone(),
            products: self.clone(),
            tickets: self.clone(),
            harvests: self.clone(),
            stock: self.clone(),
        }
    }

    pub(crate) fn add_partner(&self, company_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        self.state().partners.insert((company_id, id));
        id
    }

    pub(crate) fn add_product(
        &self,
        company_id: Uuid,
        name: &str,
        category: &str,
        subcategory: Option<&str>,
    ) -> Uuid {
        let id = Uuid::now_v7();
        self.state().products.insert(
            (company_id, id),
            CatalogProduct {
                id,
                name: name.into(),
                category: category.into(),
                subcategory: subcategory.map(str::to_string),
                removed: false,
            },
        );
        id
    }

    pub(crate) fn add_grain(&self, company_id: Uuid) -> Uuid {
        self.add_product(company_id, "Milho", "grain", Some("corn"))
    }

    pub(crate) fn remove_product(&self, company_id: Uuid, product_id: Uuid) {
        if let Some(product) = self.state().products.get_mut(&(company_id, product_id)) {
            product.removed = true;
        }
    }

    pub(crate) fn add_harvest(&self, company_id: Uuid, crop: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.state().harvests.insert((company_id, id), crop.into());
        id
    }

    pub(crate) fn add_ticket(
        &self,
        company_id: Uuid,
        direction: &str,
        net_weight_kg: i32,
        carrier_id: Option<Uuid>,
    ) -> Uuid {
        let id = Uuid::now_v7();
        self.state().tickets.insert(
            (company_id, id),
            TicketInfo {
                id,
                direction: direction.into(),
                net_weight_kg,
                carrier_id,
                second_weighing_at: Utc::now(),
            },
        );
        id
    }

    pub(crate) fn set_stock(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
        self.state()
            .stock
            .insert((company_id, product_id, owner_id, harvest_id), quantity);
    }
}

#[async_trait]
impl PartnerDirectory for FakePorts {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.state().partners.contains(&(company_id, partner_id)))
    }
}

#[async_trait]
impl ProductCatalog for FakePorts {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CatalogProduct>, UseCaseError> {
        let mut state = self.state();
        state.product_lookups.push(ids.to_vec());
        Ok(ids
            .iter()
            .filter_map(|id| state.products.get(&(company_id, *id)).cloned())
            .collect())
    }
}

#[async_trait]
impl TicketDirectory for FakePorts {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError> {
        let state = self.state();
        Ok(ids
            .iter()
            .filter_map(|id| state.tickets.get(&(company_id, *id)).cloned())
            .collect())
    }
}

#[async_trait]
impl HarvestCatalog for FakePorts {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let state = self.state();
        Ok(ids
            .iter()
            .filter_map(|id| {
                state
                    .harvests
                    .get(&(company_id, *id))
                    .map(|c| (*id, c.clone()))
            })
            .collect())
    }
}

#[async_trait]
impl StockDirectory for FakePorts {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError> {
        Ok(self
            .state()
            .stock
            .get(&(company_id, product_id, owner_id, harvest_id))
            .copied()
            .unwrap_or(0))
    }
}

pub(crate) fn at(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .unwrap()
        .with_timezone(&Utc)
}
