use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    CompanyDataCounts, CompanyDataRepository, DryerRepository, DryingCostItemRepository,
    ShiftFilter, ShiftRepository, SiloRepository,
};
use crate::enterprise::entities::dryer::Dryer;
use crate::enterprise::entities::drying_cost_items::DryingCostItems;
use crate::enterprise::entities::shift::Shift;
use crate::enterprise::entities::silo::Silo;
use crate::enterprise::value_objects::shift_period::ShiftPeriod;

#[derive(Default)]
pub struct FakeStore {
    cost_items: Mutex<Vec<DryingCostItems>>,
    dryers: Mutex<Vec<Dryer>>,
    silos: Mutex<Vec<Silo>>,
    shifts: Mutex<Vec<Shift>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeStore {
    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn cost_items(&self, company_id: Uuid) -> Option<DryingCostItems> {
        self.cost_items
            .lock()
            .unwrap()
            .iter()
            .find(|items| items.company_id() == company_id)
            .cloned()
    }

    fn first_entry(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }
}

#[async_trait]
impl DryingCostItemRepository for FakeStore {
    async fn find(&self, company_id: Uuid) -> Result<DryingCostItems, RepositoryError> {
        Ok(self
            .cost_items(company_id)
            .unwrap_or_else(|| DryingCostItems::restore(company_id, Vec::new())))
    }

    async fn replace(
        &self,
        items: &DryingCostItems,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut stored = self.cost_items.lock().unwrap();
        stored.retain(|existing| existing.company_id() != items.company_id());
        stored.push(items.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}

#[async_trait]
impl CompanyDataRepository for FakeStore {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError> {
        let shifts: Vec<Shift> = self
            .shifts
            .lock()
            .unwrap()
            .iter()
            .filter(|shift| shift.company_id() == company_id)
            .cloned()
            .collect();
        Ok(CompanyDataCounts {
            cost_items: self
                .cost_items(company_id)
                .map_or(0, |items| items.items().len() as i64),
            dryers: self
                .dryers
                .lock()
                .unwrap()
                .iter()
                .filter(|dryer| dryer.company_id() == company_id)
                .count() as i64,
            silos: self
                .silos
                .lock()
                .unwrap()
                .iter()
                .filter(|silo| silo.company_id() == company_id)
                .count() as i64,
            shifts: shifts.len() as i64,
            readings: shifts
                .iter()
                .map(|shift| shift.readings().len() as i64)
                .sum(),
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
        self.cost_items
            .lock()
            .unwrap()
            .retain(|items| items.company_id() != company_id);
        self.dryers
            .lock()
            .unwrap()
            .retain(|dryer| dryer.company_id() != company_id);
        self.silos
            .lock()
            .unwrap()
            .retain(|silo| silo.company_id() != company_id);
        self.shifts
            .lock()
            .unwrap()
            .retain(|shift| shift.company_id() != company_id);
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.first_entry(inbox);
        Ok(())
    }
}

impl FakeStore {
    pub fn replace_for_test(&self, company_id: Uuid, items: &[(Uuid, i32)]) {
        let items = DryingCostItems::new(company_id, items).unwrap();
        let mut stored = self.cost_items.lock().unwrap();
        stored.retain(|existing| existing.company_id() != company_id);
        stored.push(items);
    }
}

fn matches(name: &str, search: Option<&str>) -> bool {
    search.is_none_or(|search| name.to_lowercase().contains(&search.to_lowercase()))
}

fn page_of<T>(mut items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let start = (page.offset() as usize).min(items.len());
    let end = (start + page.limit() as usize).min(items.len());
    Page {
        items: items.drain(start..end).collect(),
        total,
    }
}

impl FakeStore {
    pub fn dryer(&self, id: Uuid) -> Option<Dryer> {
        self.dryers
            .lock()
            .unwrap()
            .iter()
            .find(|dryer| dryer.id() == id)
            .cloned()
    }

    pub fn silo(&self, id: Uuid) -> Option<Silo> {
        self.silos
            .lock()
            .unwrap()
            .iter()
            .find(|silo| silo.id() == id)
            .cloned()
    }

    pub fn shift(&self, id: Uuid) -> Option<Shift> {
        self.shifts
            .lock()
            .unwrap()
            .iter()
            .find(|shift| shift.id() == id)
            .cloned()
    }

    pub fn add_dryer(&self, dryer: Dryer) {
        self.dryers.lock().unwrap().push(dryer);
    }

    pub fn add_silo(&self, silo: Silo) {
        self.silos.lock().unwrap().push(silo);
    }

    fn check_silos(&self, silo_ids: &[Uuid]) -> Result<(), RepositoryError> {
        let silos = self.silos.lock().unwrap();
        let all_active = silo_ids.iter().all(|id| {
            silos
                .iter()
                .any(|silo| silo.id() == *id && !silo.is_removed())
        });
        if all_active {
            Ok(())
        } else {
            Err(RepositoryError::Conflict("silo".to_string()))
        }
    }

    pub fn add_shift(&self, shift: Shift) {
        self.shifts.lock().unwrap().push(shift);
    }

    fn record(&self, action: &ActionPerformed) {
        self.actions.lock().unwrap().push(action.clone());
    }
}

#[async_trait]
impl DryerRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Dryer>, RepositoryError> {
        Ok(self
            .dryer(id)
            .filter(|dryer| dryer.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Dryer>, RepositoryError> {
        Ok(self
            .dryers
            .lock()
            .unwrap()
            .iter()
            .filter(|dryer| dryer.company_id() == company_id && ids.contains(&dryer.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Dryer>, RepositoryError> {
        let mut found: Vec<Dryer> = self
            .dryers
            .lock()
            .unwrap()
            .iter()
            .filter(|dryer| {
                dryer.company_id() == company_id
                    && !dryer.is_removed()
                    && matches(dryer.name(), search)
            })
            .cloned()
            .collect();
        found.sort_by_key(|dryer| (dryer.name().to_lowercase(), dryer.id()));
        Ok(page_of(found, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.dryers.lock().unwrap().iter().any(|dryer| {
            dryer.company_id() == company_id
                && !dryer.is_removed()
                && dryer.name().to_lowercase() == name.to_lowercase()
                && Some(dryer.id()) != except
        }))
    }

    async fn register(
        &self,
        dryer: &Dryer,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.add_dryer(dryer.clone());
        self.record(action);
        Ok(())
    }

    async fn save(&self, dryer: &Dryer, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut dryers = self.dryers.lock().unwrap();
        dryers.retain(|existing| existing.id() != dryer.id());
        dryers.push(dryer.clone());
        self.record(action);
        Ok(())
    }

    async fn purge(
        &self,
        dryer: &Dryer,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        if self
            .shifts
            .lock()
            .unwrap()
            .iter()
            .any(|shift| shift.dryer_id() == dryer.id())
        {
            return Ok(false);
        }
        self.dryers
            .lock()
            .unwrap()
            .retain(|existing| existing.id() != dryer.id());
        self.record(action);
        Ok(true)
    }
}

#[async_trait]
impl SiloRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Silo>, RepositoryError> {
        Ok(self.silo(id).filter(|silo| silo.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Silo>, RepositoryError> {
        Ok(self
            .silos
            .lock()
            .unwrap()
            .iter()
            .filter(|silo| silo.company_id() == company_id && ids.contains(&silo.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Silo>, RepositoryError> {
        let mut found: Vec<Silo> = self
            .silos
            .lock()
            .unwrap()
            .iter()
            .filter(|silo| {
                silo.company_id() == company_id
                    && !silo.is_removed()
                    && matches(silo.name(), search)
            })
            .cloned()
            .collect();
        found.sort_by_key(|silo| (silo.name().to_lowercase(), silo.id()));
        Ok(page_of(found, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.silos.lock().unwrap().iter().any(|silo| {
            silo.company_id() == company_id
                && !silo.is_removed()
                && silo.name().to_lowercase() == name.to_lowercase()
                && Some(silo.id()) != except
        }))
    }

    async fn register(&self, silo: &Silo, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.add_silo(silo.clone());
        self.record(action);
        Ok(())
    }

    async fn save(&self, silo: &Silo, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut silos = self.silos.lock().unwrap();
        silos.retain(|existing| existing.id() != silo.id());
        silos.push(silo.clone());
        self.record(action);
        Ok(())
    }

    async fn purge(&self, silo: &Silo, action: &ActionPerformed) -> Result<bool, RepositoryError> {
        if self.shifts.lock().unwrap().iter().any(|shift| {
            shift
                .readings()
                .iter()
                .any(|reading| reading.values().silo_id == Some(silo.id()))
        }) {
            return Ok(false);
        }
        self.silos
            .lock()
            .unwrap()
            .retain(|existing| existing.id() != silo.id());
        self.record(action);
        Ok(true)
    }
}

#[async_trait]
impl ShiftRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Shift>, RepositoryError> {
        Ok(self
            .shift(id)
            .filter(|shift| shift.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ShiftFilter,
        page: &PageRequest,
    ) -> Result<Page<Shift>, RepositoryError> {
        let mut found: Vec<Shift> = self
            .shifts
            .lock()
            .unwrap()
            .iter()
            .filter(|shift| {
                shift.company_id() == company_id
                    && !shift.is_removed()
                    && filter.dryer_id.is_none_or(|id| shift.dryer_id() == id)
                    && filter.from.is_none_or(|from| shift.date() >= from)
                    && filter.to.is_none_or(|to| shift.date() <= to)
                    && filter.period.is_none_or(|period| shift.period() == period)
                    && filter
                        .operator_user_id
                        .is_none_or(|id| shift.operator_user_id() == id)
                    && filter
                        .product_id
                        .is_none_or(|id| shift.product_id() == Some(id))
            })
            .cloned()
            .collect();
        found.sort_by_key(|shift| {
            (
                std::cmp::Reverse(shift.date()),
                shift.period() == ShiftPeriod::Day,
                self.dryer(shift.dryer_id())
                    .map(|dryer| dryer.name().to_lowercase()),
                shift.id(),
            )
        });
        Ok(page_of(found, page))
    }

    async fn exists(
        &self,
        company_id: Uuid,
        dryer_id: Uuid,
        date: NaiveDate,
        period: ShiftPeriod,
    ) -> Result<bool, RepositoryError> {
        Ok(self.shifts.lock().unwrap().iter().any(|shift| {
            shift.company_id() == company_id
                && !shift.is_removed()
                && shift.dryer_id() == dryer_id
                && shift.date() == date
                && shift.period() == period
        }))
    }

    async fn register(
        &self,
        shift: &Shift,
        silo_ids: &[Uuid],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let dryer_active = self.dryers.lock().unwrap().iter().any(|dryer| {
            dryer.id() == shift.dryer_id()
                && dryer.company_id() == shift.company_id()
                && !dryer.is_removed()
        });
        if !dryer_active {
            return Err(RepositoryError::Conflict("dryer".to_string()));
        }
        self.check_silos(silo_ids)?;
        let taken = self.shifts.lock().unwrap().iter().any(|existing| {
            existing.dryer_id() == shift.dryer_id()
                && existing.date() == shift.date()
                && existing.period() == shift.period()
                && !existing.is_removed()
        });
        if taken {
            return Err(RepositoryError::Conflict(
                "shifts_dryer_date_period_key".to_string(),
            ));
        }
        self.add_shift(shift.clone());
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        shift: &Shift,
        new_silo_ids: &[Uuid],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.check_silos(new_silo_ids)?;
        let mut shifts = self.shifts.lock().unwrap();
        let stored = shifts
            .iter_mut()
            .find(|existing| existing.id() == shift.id())
            .ok_or_else(|| RepositoryError::Conflict("shift".to_string()))?;
        if stored.version() != shift.version() || stored.is_removed() {
            return Err(RepositoryError::Conflict("shift".to_string()));
        }
        *stored = shift.clone();
        stored.bump_version();
        self.record(action);
        Ok(())
    }

    async fn purge(&self, shift: &Shift, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.shifts
            .lock()
            .unwrap()
            .retain(|existing| existing.id() != shift.id());
        self.record(action);
        Ok(())
    }
}
