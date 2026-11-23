use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};

#[derive(Default)]
pub(crate) struct FakePorts {
    partners: Mutex<HashMap<(Uuid, Uuid), String>>,
    products: Mutex<Vec<(Uuid, CatalogProduct)>>,
    members: Mutex<HashSet<(Uuid, Uuid, String)>>,
    harvests: Mutex<HashSet<(Uuid, Uuid)>>,
}

impl FakePorts {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn add_partner(&self, company_id: Uuid, partner_id: Uuid) {
        self.partners
            .lock()
            .unwrap()
            .insert((company_id, partner_id), "Parceiro".into());
    }

    pub(crate) fn add_product(&self, company_id: Uuid, id: Uuid, measured_in_kilograms: bool) {
        self.products.lock().unwrap().push((
            company_id,
            CatalogProduct {
                id,
                name: "Milho".into(),
                measured_in_kilograms,
            },
        ));
    }

    pub(crate) fn add_named_product(&self, company_id: Uuid, id: Uuid, name: &str) {
        self.products.lock().unwrap().push((
            company_id,
            CatalogProduct {
                id,
                name: name.into(),
                measured_in_kilograms: true,
            },
        ));
    }

    pub(crate) fn allow(&self, company_id: Uuid, user_id: Uuid, permission: &str) {
        self.members
            .lock()
            .unwrap()
            .insert((company_id, user_id, permission.into()));
    }

    pub(crate) fn add_harvest(&self, company_id: Uuid, harvest_id: Uuid) {
        self.harvests
            .lock()
            .unwrap()
            .insert((company_id, harvest_id));
    }
}

#[async_trait]
impl PartnerDirectory for FakePorts {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self
            .partners
            .lock()
            .unwrap()
            .contains_key(&(company_id, partner_id)))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let partners = self.partners.lock().unwrap();
        Ok(ids
            .iter()
            .filter_map(|id| partners.get(&(company_id, *id)).map(|n| (*id, n.clone())))
            .collect())
    }
}

#[async_trait]
impl ProductCatalog for FakePorts {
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

#[async_trait]
impl MembershipDirectory for FakePorts {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(self
            .members
            .lock()
            .unwrap()
            .contains(&(company_id, user_id, permission.to_string())))
    }
}

#[async_trait]
impl HarvestCatalog for FakePorts {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self
            .harvests
            .lock()
            .unwrap()
            .contains(&(company_id, harvest_id)))
    }
}
