use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};
use crate::application::repositories::traits::field_repository::{FieldFilter, FieldRepository};
use crate::application::repositories::traits::planting_repository::{
    PlantingFilter, PlantingRepository,
};
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::planting::Planting;
use crate::enterprise::entities::property::Property;

#[derive(Default)]
pub struct FakeStore {
    properties: Mutex<Vec<Property>>,
    fields: Mutex<Vec<Field>>,
    plantings: Mutex<Vec<Planting>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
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

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn record(&self, action: &ActionPerformed) {
        self.actions.lock().unwrap().push(action.clone());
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
                && field.name() == name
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
        if FieldRepository::name_taken(
            self,
            field.company_id(),
            field.property_id(),
            field.name(),
            None,
        )
        .await?
        {
            return Err(conflict("fields_name_key"));
        }
        self.add_field(field.clone());
        self.record(action);
        Ok(())
    }

    async fn save(&self, field: &Field, action: &ActionPerformed) -> Result<(), RepositoryError> {
        if !field.is_removed()
            && FieldRepository::name_taken(
                self,
                field.company_id(),
                field.property_id(),
                field.name(),
                Some(field.id()),
            )
            .await?
        {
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
        self.plantings
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != planting.id());
        self.record(action);
        Ok(())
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
            plantings: self
                .plantings
                .lock()
                .unwrap()
                .iter()
                .filter(|planting| planting.company_id() == company_id)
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
