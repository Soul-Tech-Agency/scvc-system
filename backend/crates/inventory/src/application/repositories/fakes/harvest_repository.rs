use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::harvest_repository::{
    HarvestFilter, HarvestRepository,
};
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::value_objects::crop::Crop;

#[derive(Default)]
pub struct FakeHarvestRepository {
    harvests: Mutex<Vec<Harvest>>,
    with_stock: Mutex<HashSet<Uuid>>,
    stock_arriving: Mutex<HashSet<Uuid>>,
    in_use: Mutex<HashSet<Uuid>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeHarvestRepository {
    pub fn with(harvests: Vec<Harvest>) -> Self {
        Self {
            harvests: Mutex::new(harvests),
            ..Self::default()
        }
    }

    pub fn holding_stock(self, harvest_id: Uuid) -> Self {
        self.with_stock.lock().unwrap().insert(harvest_id);
        self
    }

    pub fn with_stock_arriving(self, harvest_id: Uuid) -> Self {
        self.stock_arriving.lock().unwrap().insert(harvest_id);
        self
    }

    pub fn used(self, harvest_id: Uuid) -> Self {
        self.in_use.lock().unwrap().insert(harvest_id);
        self
    }

    pub fn stored(&self, id: Uuid) -> Option<Harvest> {
        self.all().into_iter().find(|harvest| harvest.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<Harvest> {
        self.harvests.lock().unwrap().clone()
    }

    fn conflicts(stored: &Harvest, other: &Harvest) -> bool {
        stored.id() != other.id()
            && stored.company_id() == other.company_id()
            && !stored.is_removed()
            && !other.is_removed()
            && (stored.name() == other.name() || stored.overlaps(other))
    }
}

#[async_trait]
impl HarvestRepository for FakeHarvestRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        Ok(self
            .find_any(company_id, id)
            .await?
            .filter(|harvest| !harvest.is_removed()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|harvest| harvest.company_id() == company_id && harvest.id() == id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Harvest>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|harvest| harvest.company_id() == company_id && ids.contains(&harvest.id()))
            .collect())
    }

    async fn of_crop(&self, company_id: Uuid, crop: Crop) -> Result<Vec<Harvest>, RepositoryError> {
        let mut harvests: Vec<Harvest> = self
            .all()
            .into_iter()
            .filter(|harvest| {
                harvest.company_id() == company_id
                    && harvest.crop() == crop
                    && !harvest.is_removed()
            })
            .collect();
        harvests.sort_by_key(|harvest| std::cmp::Reverse((harvest.starts_on(), harvest.id())));
        Ok(harvests)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestFilter,
        page: &PageRequest,
    ) -> Result<Page<Harvest>, RepositoryError> {
        let mut harvests: Vec<Harvest> = self
            .all()
            .into_iter()
            .filter(|harvest| harvest.company_id() == company_id && !harvest.is_removed())
            .filter(|harvest| filter.crop.is_none_or(|crop| harvest.crop() == crop))
            .filter(|harvest| filter.date.is_none_or(|date| harvest.contains(date)))
            .collect();
        harvests.sort_by_key(|harvest| std::cmp::Reverse((harvest.starts_on(), harvest.id())));
        Ok(paginate(harvests, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|harvest| {
            harvest.company_id() == company_id
                && !harvest.is_removed()
                && harvest.name() == name
                && Some(harvest.id()) != except
        }))
    }

    async fn has_stock(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.with_stock.lock().unwrap().contains(&id))
    }

    async fn in_use(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.in_use.lock().unwrap().contains(&id))
    }

    async fn register(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut harvests = self.harvests.lock().unwrap();
        if harvests
            .iter()
            .any(|stored| stored.id() == harvest.id() || Self::conflicts(stored, harvest))
        {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        }
        harvests.push(harvest.clone());
        drop(harvests);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut harvests = self.harvests.lock().unwrap();
        let Some(index) = harvests.iter().position(|stored| {
            stored.id() == harvest.id() && stored.company_id() == harvest.company_id()
        }) else {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        };
        if harvests
            .iter()
            .any(|stored| Self::conflicts(stored, harvest))
        {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        }
        let holds_stock = self.with_stock.lock().unwrap().contains(&harvest.id())
            || self.stock_arriving.lock().unwrap().contains(&harvest.id());
        if harvest.is_removed() && !harvests[index].is_removed() && holds_stock {
            return Err(RepositoryError::Conflict(
                "inventory.stock_balances".to_string(),
            ));
        }
        harvests[index] = harvest.clone();
        drop(harvests);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn purge(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut harvests = self.harvests.lock().unwrap();
        let before = harvests.len();
        harvests.retain(|stored| {
            stored.id() != harvest.id() || stored.company_id() != harvest.company_id()
        });
        if harvests.len() == before {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        }
        drop(harvests);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}
