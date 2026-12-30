use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::scale_repository::{
    AutoReversalVolume, ScaleRepository,
};
use crate::enterprise::entities::scale::{Scale, ScaleKind};
use crate::enterprise::value_objects::scale_review::{
    AUTO_REVERSAL_WINDOW, EventActorKind, RemovalEventKind,
};

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("weighing.scales".to_string())
}

impl FakeStore {
    pub(super) fn is_manual_scale(&self, id: Uuid) -> bool {
        self.scale(id)
            .is_some_and(|scale| scale.kind() == ScaleKind::Manual)
    }

    fn physical(&self, id: Uuid) -> bool {
        self.scale(id)
            .is_some_and(|scale| scale.kind() == ScaleKind::Scale)
    }
}

#[async_trait]
impl ScaleRepository for FakeStore {
    async fn manual(&self, company_id: Uuid) -> Result<Option<Scale>, RepositoryError> {
        Ok(self
            .scales
            .lock()
            .unwrap()
            .iter()
            .find(|scale| scale.company_id() == company_id && scale.kind() == ScaleKind::Manual)
            .cloned())
    }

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
            .filter(|scale| scale.company_id() == company_id && scale.kind() == ScaleKind::Scale))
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
            .filter(|scale| {
                scale.company_id() == company_id
                    && scale.kind() == ScaleKind::Scale
                    && ids.contains(&scale.id())
            })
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
            .filter(|scale| {
                scale.company_id() == company_id
                    && scale.kind() == ScaleKind::Scale
                    && !scale.is_removed()
            })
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
                && scale.kind() == ScaleKind::Scale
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
            if ticket.company_id() != company_id
                || !ids.contains(&ticket.scale_id())
                || !self.physical(ticket.scale_id())
            {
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
            .any(|ticket| ticket.company_id() == company_id && ticket.scale_id() == id)
            && self.physical(id))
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

    async fn auto_reversal_volumes(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        now: DateTime<Utc>,
    ) -> Result<HashMap<Uuid, AutoReversalVolume>, RepositoryError> {
        let tickets = self.tickets.lock().unwrap().clone();
        Ok(ids
            .iter()
            .filter(|id| {
                self.scale(**id).is_some_and(|scale| {
                    scale.company_id() == company_id && scale.kind() == ScaleKind::Scale
                })
            })
            .map(|id| {
                let of_scale: Vec<_> = tickets
                    .iter()
                    .filter(|ticket| ticket.company_id() == company_id && ticket.scale_id() == *id)
                    .collect();
                let recent: Vec<_> = of_scale
                    .iter()
                    .filter(|ticket| {
                        ticket.second_weighing_at() > now - chrono::Duration::days(30)
                            && ticket.second_weighing_at() <= now
                    })
                    .collect();
                let mut days: Vec<_> = recent
                    .iter()
                    .map(|ticket| {
                        ticket
                            .second_weighing_at()
                            .with_timezone(&chrono_tz::America::Sao_Paulo)
                            .date_naive()
                    })
                    .collect();
                days.sort();
                days.dedup();
                let used = of_scale
                    .iter()
                    .flat_map(|ticket| ticket.scale_removals())
                    .flat_map(|removal| removal.events())
                    .filter(|event| {
                        event.kind() == RemovalEventKind::ReversalRequested
                            && event.actor().kind == EventActorKind::System
                            && event.at() > now - AUTO_REVERSAL_WINDOW
                    })
                    .count()
                    + of_scale
                        .iter()
                        .flat_map(|ticket| ticket.scale_changes())
                        .filter(|change| {
                            change.automatic()
                                && change
                                    .reversal_requested_at()
                                    .is_some_and(|at| at > now - AUTO_REVERSAL_WINDOW)
                        })
                        .count();
                (
                    *id,
                    AutoReversalVolume {
                        tickets: recent.len() as i64,
                        days_with_tickets: days.len() as i64,
                        used_last_24h: used as i64,
                    },
                )
            })
            .collect())
    }

    async fn set_auto_reversal(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        ScaleRepository::save(self, scale, action).await
    }

    async fn save(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut scales = self.scales.lock().unwrap();
        let Some(index) = scales.iter().position(|stored| {
            stored.id() == scale.id()
                && stored.company_id() == scale.company_id()
                && stored.kind() == ScaleKind::Scale
        }) else {
            return Err(conflict());
        };
        scales[index] = scale.clone();
        drop(scales);
        if scale.is_removed() {
            self.open_tickets
                .lock()
                .unwrap()
                .retain(|entry| entry.scale_id != scale.id());
        }
        self.record(action, &[]);
        Ok(())
    }

    async fn purge(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError> {
        if !self.physical(scale.id()) {
            return Err(conflict());
        }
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
