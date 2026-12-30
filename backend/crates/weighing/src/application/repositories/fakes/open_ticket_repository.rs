use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::open_ticket_repository::{
    OpenTicketEntry, OpenTicketRepository,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::value_objects::open_ticket::OpenTicket;

#[async_trait]
impl OpenTicketRepository for FakeStore {
    async fn replace(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        tickets: &[OpenTicket],
        reported_at: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        let Some(scale) = ScaleRepository::find_by_id(self, company_id, scale_id).await? else {
            return Ok(false);
        };
        self.open_tickets_reports
            .lock()
            .unwrap()
            .insert(scale_id, reported_at);
        let mut stored = self.open_tickets.lock().unwrap();
        stored.retain(|entry| entry.scale_id != scale_id);
        stored.extend(tickets.iter().map(|ticket| OpenTicketEntry {
            scale_id,
            scale_name: scale.name().to_string(),
            reported_at,
            ticket: ticket.clone(),
        }));
        Ok(true)
    }

    async fn list(
        &self,
        company_id: Uuid,
        scale_id: Option<Uuid>,
        reported_after: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<OpenTicketEntry>, RepositoryError> {
        let registered = self.tickets();
        let mut entries: Vec<OpenTicketEntry> = self
            .open_tickets
            .lock()
            .unwrap()
            .iter()
            .filter(|entry| {
                self.scale(entry.scale_id)
                    .is_some_and(|scale| scale.company_id() == company_id && !scale.is_removed())
                    && scale_id.is_none_or(|id| id == entry.scale_id)
                    && entry.reported_at > reported_after
                    && !registered.iter().any(|ticket| {
                        ticket.scale_id() == entry.scale_id
                            && ticket.external_id() == entry.ticket.external_id
                    })
            })
            .cloned()
            .collect();
        entries.sort_by_key(|entry| {
            (
                entry.ticket.first_weighing_at.is_none(),
                entry.ticket.first_weighing_at,
                entry.scale_id,
                entry.ticket.external_id.clone(),
            )
        });
        Ok(paginate(entries, page))
    }

    async fn last_reported_at(
        &self,
        company_id: Uuid,
        scale_id: Option<Uuid>,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        Ok(self
            .open_tickets_reports
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| {
                self.scale(**id)
                    .is_some_and(|scale| scale.company_id() == company_id && !scale.is_removed())
                    && scale_id.is_none_or(|wanted| wanted == **id)
            })
            .map(|(_, reported_at)| *reported_at)
            .max())
    }
}
