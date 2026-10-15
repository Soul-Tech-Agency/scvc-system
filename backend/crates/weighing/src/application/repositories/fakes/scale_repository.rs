use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::scale::Scale;

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("weighing.scales".to_string())
}

#[async_trait]
impl ScaleRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError> {
        Ok(ScaleRepository::find_any(self, company_id, id)
            .await?
            .filter(|scale| !scale.is_removed()))
    }

    async fn find_any(&self, company_id: Uuid, id: Uuid) -> Result<Option<Scale>, RepositoryError> {
        Ok(self
            .scale(id)
            .filter(|scale| scale.company_id() == company_id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Scale>, RepositoryError> {
        Ok(self
            .scales
            .lock()
            .unwrap()
            .iter()
            .filter(|scale| scale.company_id() == company_id && ids.contains(&scale.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Scale>, RepositoryError> {
        let mut scales: Vec<Scale> = self
            .scales
            .lock()
            .unwrap()
            .iter()
            .filter(|scale| scale.company_id() == company_id && !scale.is_removed())
            .cloned()
            .collect();
        scales.sort_by(|left, right| (left.name(), left.id()).cmp(&(right.name(), right.id())));
        Ok(paginate(scales, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.scales.lock().unwrap().iter().any(|scale| {
            scale.company_id() == company_id
                && !scale.is_removed()
                && scale.name() == name
                && Some(scale.id()) != except
        }))
    }

    async fn last_tickets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DateTime<Utc>>, RepositoryError> {
        let mut last: HashMap<Uuid, DateTime<Utc>> = HashMap::new();
        for ticket in self.tickets.lock().unwrap().iter() {
            if ticket.company_id() != company_id || !ids.contains(&ticket.scale_id()) {
                continue;
            }
            let entry = last.entry(ticket.scale_id()).or_insert(ticket.created_at());
            *entry = (*entry).max(ticket.created_at());
        }
        Ok(last)
    }

    async fn has_tickets(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self
            .tickets
            .lock()
            .unwrap()
            .iter()
            .any(|ticket| ticket.company_id() == company_id && ticket.scale_id() == id))
    }

    async fn register(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut scales = self.scales.lock().unwrap();
        if scales.iter().any(|stored| {
            stored.id() == scale.id()
                || (stored.company_id() == scale.company_id()
                    && !stored.is_removed()
                    && stored.name() == scale.name())
        }) {
            return Err(conflict());
        }
        scales.push(scale.clone());
        drop(scales);
        self.record(action, &[]);
        Ok(())
    }

    async fn save(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut scales = self.scales.lock().unwrap();
        let Some(index) = scales.iter().position(|stored| {
            stored.id() == scale.id() && stored.company_id() == scale.company_id()
        }) else {
            return Err(conflict());
        };
        scales[index] = scale.clone();
        drop(scales);
        self.record(action, &[]);
        Ok(())
    }

    async fn purge(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError> {
        if ScaleRepository::has_tickets(self, scale.company_id(), scale.id()).await? {
            return Err(RepositoryError::Conflict("weighing.tickets".to_string()));
        }
        self.scales
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != scale.id());
        self.participant_aliases
            .lock()
            .unwrap()
            .retain(|alias| alias.scale_id() != scale.id());
        self.product_aliases
            .lock()
            .unwrap()
            .retain(|alias| alias.scale_id() != scale.id());
        self.discount_aliases
            .lock()
            .unwrap()
            .retain(|alias| alias.scale_id() != scale.id());
        self.record(action, &[]);
        Ok(())
    }
}
