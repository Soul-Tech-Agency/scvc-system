use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{Attempt, CLAIMED, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::application_repository::{
    ApplicationFilter, ApplicationRepository,
};
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};
use crate::application::repositories::traits::field_repository::{FieldFilter, FieldRepository};
use crate::application::repositories::traits::harvest_record_repository::{
    HarvestRecordFilter, HarvestRecordRepository, HarvestTotals,
};
use crate::application::repositories::traits::machine_repository::{
    MachineFilter, MachineRepository,
};
use crate::application::repositories::traits::planting_repository::{
    PlantingFilter, PlantingRepository,
};
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::application::Application;
use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::harvest_record::HarvestRecord;
use crate::enterprise::entities::machine::Machine;
use crate::enterprise::entities::planting::Planting;
use crate::enterprise::entities::property::Property;

#[derive(Default)]
pub struct FakeStore {
    properties: Mutex<Vec<Property>>,
    fields: Mutex<Vec<Field>>,
    machines: Mutex<Vec<Machine>>,
    plantings: Mutex<Vec<Planting>>,
    applications: Mutex<Vec<Application>>,
    harvest_records: Mutex<Vec<HarvestRecord>>,
    events: Mutex<Vec<EventEnvelope>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    attempts: Mutex<Vec<(Attempt, Uuid)>>,
}

fn page_of<T>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let items = items
        .into_iter()
        .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
        .take(usize::try_from(page.limit()).unwrap_or(0))
        .collect();
    Page { items, total }
}

fn conflict(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
}

fn replace<T: Clone>(items: &mut [T], item: &T, same: impl Fn(&T) -> bool) {
    if let Some(stored) = items.iter_mut().find(|stored| same(stored)) {
        *stored = item.clone();
    }
}

impl FakeStore {
    pub fn add_property(&self, property: Property) {
        self.properties.lock().unwrap().push(property);
    }

    pub fn add_field(&self, field: Field) {
        self.fields.lock().unwrap().push(field);
    }

    pub fn add_machine(&self, machine: Machine) {
        self.machines.lock().unwrap().push(machine);
    }

    pub fn machine(&self, id: Uuid) -> Option<Machine> {
        self.machines
            .lock()
            .unwrap()
            .iter()
            .find(|machine| machine.id() == id)
            .cloned()
    }

    pub fn add_planting(&self, planting: Planting) {
        self.plantings.lock().unwrap().push(planting);
    }

    pub fn property(&self, id: Uuid) -> Option<Property> {
        self.properties
            .lock()
            .unwrap()
            .iter()
            .find(|property| property.id() == id)
            .cloned()
    }

    pub fn field(&self, id: Uuid) -> Option<Field> {
        self.fields
            .lock()
            .unwrap()
            .iter()
            .find(|field| field.id() == id)
            .cloned()
    }

    pub fn planting(&self, id: Uuid) -> Option<Planting> {
        self.plantings
            .lock()
            .unwrap()
            .iter()
            .find(|planting| planting.id() == id)
            .cloned()
    }

    pub fn application(&self, id: Uuid) -> Option<Application> {
        self.applications
            .lock()
            .unwrap()
            .iter()
            .find(|application| application.id() == id)
            .cloned()
    }

    pub fn add_harvest_record(&self, record: HarvestRecord) {
        self.harvest_records.lock().unwrap().push(record);
    }

    pub fn replace_harvest_record(&self, record: &HarvestRecord) {
        replace(
            &mut self.harvest_records.lock().unwrap(),
            record,
            |stored| stored.id() == record.id(),
        );
    }

    pub fn harvest_record(&self, id: Uuid) -> Option<HarvestRecord> {
        self.harvest_records
            .lock()
            .unwrap()
            .iter()
            .find(|record| record.id() == id)
            .cloned()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn record(&self, action: &ActionPerformed) {
        self.actions.lock().unwrap().push(action.clone());
    }

    fn stored_attempt(&self, attempt: &Attempt) -> Option<Stored> {
        self.attempts
            .lock()
            .unwrap()
            .iter()
            .find(|(saved, _)| {
                (saved.company_id, saved.caller_id, saved.key)
                    == (attempt.company_id, attempt.caller_id, attempt.key)
            })
            .map(|(saved, record_id)| Stored {
                request_hash: saved.request_hash.clone(),
                record_id: *record_id,
            })
    }

    fn claim(&self, attempt: Option<&Attempt>, record_id: Uuid) -> Result<(), RepositoryError> {
        let Some(attempt) = attempt else {
            return Ok(());
        };
        if self.stored_attempt(attempt).is_some() {
            return Err(conflict(CLAIMED));
        }
        self.attempts
            .lock()
            .unwrap()
            .push((attempt.clone(), record_id));
        Ok(())
    }

    fn breaks_fields_name_key(&self, field: &Field) -> bool {
        self.fields.lock().unwrap().iter().any(|stored| {
            stored.company_id() == field.company_id()
                && !stored.is_removed()
                && stored.property_id() == field.property_id()
                && stored.name() == field.name()
                && stored.id() != field.id()
        })
    }

    fn property_name(&self, id: Option<Uuid>) -> Option<String> {
        id.and_then(|id| self.property(id))
            .map(|property| property.name().to_string())
    }
}

#[async_trait]
impl PropertyRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Property>, RepositoryError> {
        Ok(self
            .property(id)
            .filter(|property| property.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Property>, RepositoryError> {
        Ok(self
            .properties
            .lock()
            .unwrap()
            .iter()
            .filter(|property| property.company_id() == company_id && ids.contains(&property.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Property>, RepositoryError> {
        let search = search.map(str::to_lowercase);
        let mut found: Vec<Property> = self
            .properties
            .lock()
            .unwrap()
            .iter()
            .filter(|property| property.company_id() == company_id && !property.is_removed())
            .filter(|property| {
                search
                    .as_deref()
                    .is_none_or(|text| property.name().to_lowercase().contains(text))
            })
            .cloned()
            .collect();
        found.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(page_of(found, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.properties.lock().unwrap().iter().any(|property| {
            property.company_id() == company_id
                && !property.is_removed()
                && property.name() == name
                && Some(property.id()) != except
        }))
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self
            .fields
            .lock()
            .unwrap()
            .iter()
            .any(|field| field.company_id() == company_id && field.property_id() == Some(id)))
    }

    async fn register(
        &self,
        property: &Property,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if PropertyRepository::name_taken(self, property.company_id(), property.name(), None)
            .await?
        {
            return Err(conflict("properties_name_key"));
        }
        self.add_property(property.clone());
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        property: &Property,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if !property.is_removed()
            && PropertyRepository::name_taken(
                self,
                property.company_id(),
                property.name(),
                Some(property.id()),
            )
            .await?
        {
            return Err(conflict("properties_name_key"));
        }
        replace(&mut self.properties.lock().unwrap(), property, |stored| {
            stored.id() == property.id()
        });
        self.record(action);
        Ok(())
    }

    async fn purge(
        &self,
        property: &Property,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if PropertyRepository::in_use(self, property.company_id(), property.id()).await? {
            return Err(conflict("fields_property_id_fkey"));
        }
        self.properties
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != property.id());
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl MachineRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Machine>, RepositoryError> {
        Ok(self
            .machine(id)
            .filter(|machine| machine.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Machine>, RepositoryError> {
        Ok(self
            .machines
            .lock()
            .unwrap()
            .iter()
            .filter(|machine| machine.company_id() == company_id && ids.contains(&machine.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MachineFilter,
        page: &PageRequest,
    ) -> Result<Page<Machine>, RepositoryError> {
        let search = filter.search.as_deref().map(str::to_lowercase);
        let mut found: Vec<Machine> = self
            .machines
            .lock()
            .unwrap()
            .iter()
            .filter(|machine| machine.company_id() == company_id)
            .filter(|machine| {
                filter
                    .active
                    .is_none_or(|active| machine.is_active() == active)
            })
            .filter(|machine| {
                search.as_deref().is_none_or(|text| {
                    [Some(machine.name()), machine.identification()]
                        .into_iter()
                        .flatten()
                        .any(|value| value.to_lowercase().contains(text))
                })
            })
            .cloned()
            .collect();
        found.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(page_of(found, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.machines.lock().unwrap().iter().any(|machine| {
            machine.company_id() == company_id
                && machine.name().to_lowercase() == name.to_lowercase()
                && Some(machine.id()) != except
        }))
    }

    async fn register(
        &self,
        machine: &Machine,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.add_machine(machine.clone());
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        machine: &Machine,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        {
            let mut machines = self.machines.lock().unwrap();
            let stored = machines
                .iter_mut()
                .find(|stored| stored.id() == machine.id() && stored.version() == machine.version())
                .ok_or_else(|| conflict("machines"))?;
            let mut next = machine.clone();
            next.bump_version();
            *stored = next;
        }
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl FieldRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Field>, RepositoryError> {
        Ok(self
            .field(id)
            .filter(|field| field.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Field>, RepositoryError> {
        Ok(self
            .fields
            .lock()
            .unwrap()
            .iter()
            .filter(|field| field.company_id() == company_id && ids.contains(&field.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &FieldFilter,
        page: &PageRequest,
    ) -> Result<Page<Field>, RepositoryError> {
        let search = filter.search.as_deref().map(str::to_lowercase);
        let found: Vec<Field> = self
            .fields
            .lock()
            .unwrap()
            .iter()
            .filter(|field| field.company_id() == company_id && !field.is_removed())
            .filter(|field| {
                filter
                    .property_id
                    .is_none_or(|id| field.property_id() == Some(id))
            })
            .filter(|field| !filter.without_property || field.property_id().is_none())
            .filter(|field| {
                search
                    .as_deref()
                    .is_none_or(|text| field.name().to_lowercase().contains(text))
            })
            .cloned()
            .collect();
        let mut keyed: Vec<(Option<String>, Field)> = found
            .into_iter()
            .map(|field| (self.property_name(field.property_id()), field))
            .collect();
        keyed.sort_by(|(a_property, a), (b_property, b)| {
            (a_property, a.name(), a.id()).cmp(&(b_property, b.name(), b.id()))
        });
        Ok(page_of(
            keyed.into_iter().map(|(_, field)| field).collect(),
            page,
        ))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        property_id: Option<Uuid>,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.fields.lock().unwrap().iter().any(|field| {
            field.company_id() == company_id
                && !field.is_removed()
                && field.property_id() == property_id
                && field.name().to_lowercase() == name.to_lowercase()
                && Some(field.id()) != except
        }))
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self
            .plantings
            .lock()
            .unwrap()
            .iter()
            .any(|planting| planting.company_id() == company_id && planting.field_id() == id))
    }

    async fn register(
        &self,
        field: &Field,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if self.breaks_fields_name_key(field) {
            return Err(conflict("fields_name_key"));
        }
        self.add_field(field.clone());
        self.record(action);
        Ok(())
    }

    async fn save(&self, field: &Field, action: &ActionPerformed) -> Result<(), RepositoryError> {
        if !field.is_removed() && self.breaks_fields_name_key(field) {
            return Err(conflict("fields_name_key"));
        }
        replace(&mut self.fields.lock().unwrap(), field, |stored| {
            stored.id() == field.id()
        });
        self.record(action);
        Ok(())
    }

    async fn purge(&self, field: &Field, action: &ActionPerformed) -> Result<(), RepositoryError> {
        if FieldRepository::in_use(self, field.company_id(), field.id()).await? {
            return Err(conflict("plantings_field_id_fkey"));
        }
        self.fields
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != field.id());
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl PlantingRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Planting>, RepositoryError> {
        Ok(self
            .planting(id)
            .filter(|planting| planting.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Planting>, RepositoryError> {
        Ok(self
            .plantings
            .lock()
            .unwrap()
            .iter()
            .filter(|planting| planting.company_id() == company_id && ids.contains(&planting.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PlantingFilter,
    ) -> Result<Vec<Planting>, RepositoryError> {
        Ok(self
            .plantings
            .lock()
            .unwrap()
            .iter()
            .filter(|planting| planting.company_id() == company_id && !planting.is_removed())
            .filter(|planting| filter.field_id.is_none_or(|id| planting.field_id() == id))
            .filter(|planting| {
                filter
                    .harvest_id
                    .is_none_or(|id| planting.harvest_id() == id)
            })
            .filter(|planting| {
                filter.property_id.is_none_or(|id| {
                    self.field(planting.field_id())
                        .is_some_and(|field| field.property_id() == Some(id))
                })
            })
            .cloned()
            .collect())
    }

    async fn exists(
        &self,
        company_id: Uuid,
        field_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.plantings.lock().unwrap().iter().any(|planting| {
            planting.company_id() == company_id
                && !planting.is_removed()
                && planting.field_id() == field_id
                && planting.harvest_id() == harvest_id
        }))
    }

    async fn register(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if self
            .field(planting.field_id())
            .is_none_or(|field| field.is_removed())
        {
            return Err(conflict("fields_active"));
        }
        if self
            .exists(
                planting.company_id(),
                planting.field_id(),
                planting.harvest_id(),
            )
            .await?
        {
            return Err(conflict("plantings_field_harvest_key"));
        }
        self.add_planting(planting.clone());
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut plantings = self.plantings.lock().unwrap();
        let stored = plantings
            .iter_mut()
            .find(|stored| stored.id() == planting.id() && stored.version() == planting.version())
            .ok_or_else(|| conflict("plantings"))?;
        let mut next = planting.clone();
        next.bump_version();
        *stored = next;
        drop(plantings);
        self.record(action);
        Ok(())
    }

    async fn purge(
        &self,
        planting: &Planting,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        PlantingRepository::save(self, planting, action).await
    }
}

#[async_trait]
impl CompanyDataRepository for FakeStore {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError> {
        Ok(CompanyDataCounts {
            properties: self
                .properties
                .lock()
                .unwrap()
                .iter()
                .filter(|property| property.company_id() == company_id)
                .count() as i64,
            fields: self
                .fields
                .lock()
                .unwrap()
                .iter()
                .filter(|field| field.company_id() == company_id)
                .count() as i64,
            machines: self
                .machines
                .lock()
                .unwrap()
                .iter()
                .filter(|machine| machine.company_id() == company_id)
                .count() as i64,
            plantings: self
                .plantings
                .lock()
                .unwrap()
                .iter()
                .filter(|planting| planting.company_id() == company_id)
                .count() as i64,
            applications: self
                .applications
                .lock()
                .unwrap()
                .iter()
                .filter(|application| application.company_id() == company_id)
                .count() as i64,
            harvest_records: self
                .harvest_records
                .lock()
                .unwrap()
                .iter()
                .filter(|record| record.company_id() == company_id)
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
        if !self
            .inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
        {
            return Ok(false);
        }
        self.attempts
            .lock()
            .unwrap()
            .retain(|(attempt, _)| attempt.company_id != company_id);
        self.machines
            .lock()
            .unwrap()
            .retain(|machine| machine.company_id() != company_id);
        self.harvest_records
            .lock()
            .unwrap()
            .retain(|record| record.company_id() != company_id);
        self.applications
            .lock()
            .unwrap()
            .retain(|application| application.company_id() != company_id);
        self.plantings
            .lock()
            .unwrap()
            .retain(|planting| planting.company_id() != company_id);
        self.fields
            .lock()
            .unwrap()
            .retain(|field| field.company_id() != company_id);
        self.properties
            .lock()
            .unwrap()
            .retain(|property| property.company_id() != company_id);
        self.record(action);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber));
        Ok(())
    }
}

impl FakeStore {
    fn matches(&self, application: &Application, filter: &ApplicationFilter) -> bool {
        let planting = self.planting(application.planting_id());
        let field = planting
            .as_ref()
            .and_then(|planting| self.field(planting.field_id()));
        filter
            .planting_id
            .is_none_or(|id| application.planting_id() == id)
            && filter
                .field_id
                .is_none_or(|id| planting.as_ref().is_some_and(|p| p.field_id() == id))
            && filter
                .harvest_id
                .is_none_or(|id| planting.as_ref().is_some_and(|p| p.harvest_id() == id))
            && filter
                .property_id
                .is_none_or(|id| field.as_ref().is_some_and(|f| f.property_id() == Some(id)))
            && filter.product_id.is_none_or(|id| {
                application
                    .items()
                    .iter()
                    .any(|item| item.product_id() == id)
            })
            && filter
                .stock_status
                .is_none_or(|status| application.stock_status() == status)
            && filter
                .started_from
                .is_none_or(|from| application.started_on() >= from)
            && filter
                .started_to
                .is_none_or(|to| application.started_on() <= to)
    }

    fn store_application(&self, application: &Application) -> Result<(), RepositoryError> {
        let mut applications = self.applications.lock().unwrap();
        let stored = applications
            .iter_mut()
            .find(|stored| {
                stored.id() == application.id() && stored.version() == application.version()
            })
            .ok_or_else(|| conflict("applications"))?;
        let mut next = application.clone();
        next.bump_version();
        *stored = next;
        Ok(())
    }
}

#[async_trait]
impl ApplicationRepository for FakeStore {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Application>, RepositoryError> {
        Ok(self
            .application(id)
            .filter(|application| application.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ApplicationFilter,
        page: &PageRequest,
    ) -> Result<Page<Application>, RepositoryError> {
        let mut found: Vec<Application> = self
            .applications
            .lock()
            .unwrap()
            .iter()
            .filter(|application| application.company_id() == company_id)
            .cloned()
            .collect();
        found.retain(|application| self.matches(application, filter));
        found.sort_by(|a, b| {
            (b.started_on(), b.created_at(), b.id()).cmp(&(a.started_on(), a.created_at(), a.id()))
        });
        Ok(page_of(found, page))
    }

    async fn posted(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<Vec<Application>, RepositoryError> {
        let filter = ApplicationFilter {
            stock_status: Some(crate::enterprise::value_objects::stock_status::StockStatus::Posted),
            ..ApplicationFilter::default()
        };
        let mut found: Vec<Application> = self
            .applications
            .lock()
            .unwrap()
            .iter()
            .filter(|application| application.company_id() == company_id)
            .cloned()
            .collect();
        found.retain(|application| {
            planting_ids.contains(&application.planting_id()) && self.matches(application, &filter)
        });
        found.sort_by(|a, b| {
            (b.started_on(), b.created_at(), b.id()).cmp(&(a.started_on(), a.created_at(), a.id()))
        });
        Ok(found)
    }

    async fn in_use(&self, company_id: Uuid, planting_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.applications.lock().unwrap().iter().any(|application| {
            application.company_id() == company_id && application.planting_id() == planting_id
        }))
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self.stored_attempt(attempt))
    }

    async fn register(
        &self,
        application: &Application,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let active = self
            .planting(application.planting_id())
            .filter(|planting| !planting.is_removed())
            .and_then(|planting| self.field(planting.field_id()))
            .is_some_and(|field| !field.is_removed());
        if !active {
            return Err(conflict("plantings_active"));
        }
        self.claim(attempt, application.id())?;
        self.applications.lock().unwrap().push(application.clone());
        self.events.lock().unwrap().extend_from_slice(events);
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        application: &Application,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.store_application(application)?;
        self.events.lock().unwrap().extend_from_slice(events);
        self.record(action);
        Ok(())
    }

    async fn apply(
        &self,
        application: &Application,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if self
            .inbox
            .lock()
            .unwrap()
            .contains(&(inbox.event_id, inbox.subscriber))
        {
            return Ok(false);
        }
        self.store_application(application)?;
        self.inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber));
        self.record(action);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        Ok(self
            .inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber)))
    }
}

impl FakeStore {
    fn matches_record(&self, record: &HarvestRecord, filter: &HarvestRecordFilter) -> bool {
        let planting = self.planting(record.planting_id());
        let field = planting
            .as_ref()
            .and_then(|planting| self.field(planting.field_id()));
        filter
            .planting_id
            .is_none_or(|id| record.planting_id() == id)
            && filter
                .field_id
                .is_none_or(|id| planting.as_ref().is_some_and(|p| p.field_id() == id))
            && filter
                .harvest_id
                .is_none_or(|id| planting.as_ref().is_some_and(|p| p.harvest_id() == id))
            && filter
                .property_id
                .is_none_or(|id| field.as_ref().is_some_and(|f| f.property_id() == Some(id)))
            && filter
                .destination_id
                .is_none_or(|id| record.destination_id() == Some(id))
            && filter.ticket_code.as_deref().is_none_or(|code| {
                let normalized = |code: &str| code.trim().to_lowercase();
                record.ticket_code().map(normalized) == Some(normalized(code))
            })
            && filter
                .harvested_from
                .is_none_or(|from| record.harvested_on() >= from)
            && filter
                .harvested_to
                .is_none_or(|to| record.harvested_on() <= to)
    }

    fn records_of(&self, company_id: Uuid) -> Vec<HarvestRecord> {
        self.harvest_records
            .lock()
            .unwrap()
            .iter()
            .filter(|record| record.company_id() == company_id)
            .cloned()
            .collect()
    }
}

#[async_trait]
impl HarvestRecordRepository for FakeStore {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<HarvestRecord>, RepositoryError> {
        Ok(self
            .harvest_record(id)
            .filter(|record| record.company_id() == company_id))
    }

    async fn find_by_ticket(
        &self,
        company_id: Uuid,
        ticket_code: &str,
        ticket_id: Option<Uuid>,
        except: Uuid,
    ) -> Result<Option<HarvestRecord>, RepositoryError> {
        let normalized = |code: &str| code.trim().to_lowercase();
        Ok(self
            .records_of(company_id)
            .into_iter()
            .filter(|record| {
                !record.is_removed()
                    && record.id() != except
                    && (record.ticket_code().map(normalized) == Some(normalized(ticket_code))
                        || ticket_id.is_some_and(|id| {
                            record.ticket().is_some_and(|ticket| ticket.id == id)
                        }))
            })
            .max_by_key(|record| (record.harvested_on(), record.created_at(), record.id())))
    }

    async fn linked_to_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<HarvestRecord>, RepositoryError> {
        let mut found = self.records_of(company_id);
        found.retain(|record| {
            let linked = record.ticket();
            !record.is_removed() && linked.is_some_and(|ticket| ticket_ids.contains(&ticket.id))
        });
        found.sort_by_key(|record| (record.created_at(), record.id()));
        Ok(found)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<HarvestRecord>, RepositoryError> {
        let mut found = self.records_of(company_id);
        found.retain(|record| !record.is_removed() && self.matches_record(record, filter));
        found.sort_by(|a, b| {
            (b.harvested_on(), b.created_at(), b.id()).cmp(&(
                a.harvested_on(),
                a.created_at(),
                a.id(),
            ))
        });
        Ok(page_of(found, page))
    }

    async fn totals(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, HarvestTotals>, RepositoryError> {
        let mut totals: HashMap<Uuid, HarvestTotals> = HashMap::new();
        for record in self.records_of(company_id) {
            if record.is_removed() || !planting_ids.contains(&record.planting_id()) {
                continue;
            }
            let total = totals.entry(record.planting_id()).or_default();
            total.net_grams += i128::from(record.net_grams());
            total.final_grams += i128::from(record.final_grams());
        }
        Ok(totals)
    }

    async fn in_use(&self, company_id: Uuid, planting_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self
            .records_of(company_id)
            .iter()
            .any(|record| record.planting_id() == planting_id))
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self.stored_attempt(attempt))
    }

    async fn register(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let active = self
            .planting(record.planting_id())
            .filter(|planting| !planting.is_removed())
            .and_then(|planting| self.field(planting.field_id()))
            .is_some_and(|field| !field.is_removed());
        if !active {
            return Err(conflict("plantings_active"));
        }
        self.claim(attempt, record.id())?;
        self.harvest_records.lock().unwrap().push(record.clone());
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut records = self.harvest_records.lock().unwrap();
        let stored = records
            .iter_mut()
            .find(|stored| stored.id() == record.id() && stored.version() == record.version())
            .ok_or_else(|| conflict("harvest_records"))?;
        let mut next = record.clone();
        next.bump_version();
        *stored = next;
        drop(records);
        self.record(action);
        Ok(())
    }

    async fn purge(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.harvest_records
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != record.id());
        self.record(action);
        Ok(())
    }
}
