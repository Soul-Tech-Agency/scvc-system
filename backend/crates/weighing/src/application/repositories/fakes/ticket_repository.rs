use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::ticket_repository::{
    Admission, Admit, AwaitingScale, Decide, PresenceVerdict, ScaleEvent, StockAnswer,
    TicketAliases, TicketFilter, TicketKey, TicketRepository,
};
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale_removal::ScaleRemoval;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::stock_status::StockStatus;

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("weighing.tickets".to_string())
}

impl FakeStore {
    fn product_alias_of(&self, ticket: &Ticket) -> Option<ProductAlias> {
        ticket
            .product()
            .and_then(|product| self.product_alias(product.alias_id()))
    }

    fn participant_alias_of(
        &self,
        ticket: &Ticket,
        partner_type: PartnerType,
    ) -> Option<ParticipantAlias> {
        ticket
            .participant(partner_type)
            .and_then(|participant| self.participant_alias(participant.alias_id()))
    }

    fn matches(&self, ticket: &Ticket, filter: &TicketFilter) -> bool {
        let participant_aliases: Vec<(PartnerType, ParticipantAlias)> = ticket
            .participants()
            .iter()
            .filter_map(|participant| {
                self.participant_alias(participant.alias_id())
                    .map(|alias| (participant.partner_type(), alias))
            })
            .collect();
        let product_alias = self.product_alias_of(ticket);
        filter.scale_id.is_none_or(|id| ticket.scale_id() == id)
            && filter.period.contains(ticket.second_weighing_at())
            && filter
                .scale_code
                .as_deref()
                .is_none_or(|code| ticket.scale_code() == code)
            && filter
                .direction
                .is_none_or(|direction| ticket.direction() == direction)
            && filter
                .third_party
                .is_none_or(|third_party| ticket.third_party() == third_party)
            && filter
                .corrected
                .is_none_or(|corrected| ticket.is_corrected() == corrected)
            && filter.removed_at_scale.is_none_or(|wanted| {
                ticket
                    .pending_scale_removal()
                    .is_some_and(ScaleRemoval::is_open)
                    == wanted
            })
            && filter
                .stock_status
                .is_none_or(|status| ticket.stock().status() == status)
            && filter.product_alias_id.is_none_or(|id| {
                ticket
                    .product()
                    .is_some_and(|product| product.alias_id() == id)
            })
            && filter.participant_alias_id.is_none_or(|id| {
                ticket
                    .participants()
                    .iter()
                    .any(|participant| participant.alias_id() == id)
            })
            && filter.product_id.is_none_or(|id| {
                product_alias
                    .as_ref()
                    .is_some_and(|alias| alias.product_id() == Some(id))
            })
            && filter.partner.is_none_or(|partner| {
                participant_aliases.iter().any(|(partner_type, alias)| {
                    alias.partner_id() == Some(partner.partner_id)
                        && partner
                            .partner_type
                            .is_none_or(|wanted| wanted == *partner_type)
                })
            })
            && filter.search.as_ref().is_none_or(|search| {
                let text = search.text.to_lowercase();
                let name_matches = |name: Option<&str>, normalized: Option<&str>| {
                    name.is_some_and(|name| name.to_lowercase().contains(&text))
                        || search.name.as_ref().zip(normalized).is_some_and(
                            |(wanted, normalized)| normalized.contains(wanted.as_str()),
                        )
                };
                ticket.scale_code().to_lowercase().contains(&text)
                    || ticket.external_id().to_lowercase().contains(&text)
                    || search.plate.as_deref().is_some_and(|plate| {
                        ticket
                            .tractor_plate()
                            .into_iter()
                            .chain(ticket.trailer_plates())
                            .any(|stored| stored.as_str().contains(plate))
                    })
                    || ticket.participants().iter().any(|participant| {
                        let alias = self.participant_alias(participant.alias_id());
                        name_matches(
                            participant.name(),
                            alias.as_ref().map(|alias| alias.normalized_name().as_str()),
                        )
                    })
                    || ticket.product().is_some_and(|product| {
                        name_matches(
                            product.name(),
                            product_alias
                                .as_ref()
                                .map(|alias| alias.normalized_name().as_str()),
                        )
                    })
            })
    }

    fn links_complete(&self, ticket: &Ticket) -> bool {
        self.product_alias_of(ticket)
            .is_some_and(|alias| alias.product_id().is_some())
            && self
                .participant_alias_of(ticket, PartnerType::Producer)
                .is_some_and(|alias| alias.link().is_linked())
    }

    fn store_ticket(&self, ticket: &Ticket) -> Result<(), RepositoryError> {
        let mut tickets = self.tickets.lock().unwrap();
        let Some(index) = tickets.iter().position(|stored| {
            stored.id() == ticket.id() && stored.company_id() == ticket.company_id()
        }) else {
            return Err(conflict());
        };
        if tickets[index].version() != ticket.version() {
            return Err(conflict());
        }
        tickets[index] = ticket.with_next_version();
        Ok(())
    }

    fn resolve(&self, candidates: &TicketAliases) -> TicketAliases {
        let mut resolved = TicketAliases::default();
        if let Some(candidate) = &candidates.product {
            let mut aliases = self.product_aliases.lock().unwrap();
            let stored = match aliases.iter_mut().find(|alias| {
                alias.scale_id() == candidate.scale_id()
                    && alias.external_id() == candidate.external_id()
            }) {
                Some(alias) => {
                    if let Some(name) = candidate.name() {
                        alias.rename(name).unwrap();
                    }
                    alias.clone()
                }
                None => {
                    aliases.push(candidate.clone());
                    candidate.clone()
                }
            };
            resolved.product = Some(stored);
        }
        for candidate in &candidates.participants {
            let mut aliases = self.participant_aliases.lock().unwrap();
            let stored = match aliases.iter_mut().find(|alias| {
                alias.scale_id() == candidate.scale_id()
                    && alias.partner_type() == candidate.partner_type()
                    && alias.external_id() == candidate.external_id()
            }) {
                Some(alias) => {
                    if let Some(name) = candidate.name() {
                        alias.rename(name).unwrap();
                    }
                    alias.clone()
                }
                None => {
                    aliases.push(candidate.clone());
                    candidate.clone()
                }
            };
            resolved.participants.push(stored);
        }
        for candidate in &candidates.discounts {
            let mut aliases = self.discount_aliases.lock().unwrap();
            let stored = match aliases.iter_mut().find(|alias| {
                alias.scale_id() == candidate.scale_id()
                    && alias.external_id() == candidate.external_id()
            }) {
                Some(alias) => {
                    if let Some(name) = candidate.name() {
                        alias.rename(name).unwrap();
                    }
                    alias.clone()
                }
                None => {
                    aliases.push(candidate.clone());
                    candidate.clone()
                }
            };
            resolved.discounts.push(stored);
        }
        resolved
    }
}

#[async_trait]
impl TicketRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(TicketRepository::find_any(self, company_id, id)
            .await?
            .filter(|ticket| !ticket.is_removed()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(self
            .ticket(id)
            .filter(|ticket| ticket.company_id() == company_id))
    }

    async fn find_by_external_id(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(self.tickets().into_iter().find(|ticket| {
            ticket.company_id() == company_id
                && ticket.scale_id() == scale_id
                && ticket.external_id() == external_id
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TicketFilter,
        page: &PageRequest,
    ) -> Result<Page<Ticket>, RepositoryError> {
        let mut tickets: Vec<Ticket> = self
            .tickets()
            .into_iter()
            .filter(|ticket| ticket.company_id() == company_id && !ticket.is_removed())
            .filter(|ticket| self.matches(ticket, filter))
            .collect();
        tickets.sort_by_key(|ticket| std::cmp::Reverse((ticket.second_weighing_at(), ticket.id())));
        Ok(paginate(tickets, page))
    }

    async fn register(
        &self,
        candidates: &TicketAliases,
        admit: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        let snapshot = (
            self.product_aliases.lock().unwrap().clone(),
            self.participant_aliases.lock().unwrap().clone(),
            self.discount_aliases.lock().unwrap().clone(),
        );
        let rollback = || {
            *self.product_aliases.lock().unwrap() = snapshot.0.clone();
            *self.participant_aliases.lock().unwrap() = snapshot.1.clone();
            *self.discount_aliases.lock().unwrap() = snapshot.2.clone();
        };
        let mut resolved = self.resolve(candidates);
        if let Some(change) = self.aliases_on_write.lock().unwrap().take() {
            change(&mut resolved);
        }
        let admission = match admit(&resolved) {
            Ok(admission) => admission,
            Err(error) => {
                rollback();
                return Err(RepositoryError::Unexpected(Box::new(error)));
            }
        };
        let mut tickets = self.tickets.lock().unwrap();
        if tickets.iter().any(|stored| {
            stored.id() == admission.ticket.id()
                || (stored.scale_id() == admission.ticket.scale_id()
                    && stored.external_id() == admission.ticket.external_id())
        }) {
            drop(tickets);
            rollback();
            return Err(RepositoryError::Conflict(
                "tickets_external_id_key".to_string(),
            ));
        }
        if let Some(event) = &admission.scale_event
            && let Err(error) = self.insert_event(event)
        {
            drop(tickets);
            rollback();
            return Err(error);
        }
        tickets.push(admission.ticket.clone());
        drop(tickets);
        self.record(&admission.action, &admission.events);
        Ok(admission.ticket)
    }

    async fn resend(
        &self,
        candidates: &TicketAliases,
        apply: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        let snapshot = (
            self.product_aliases.lock().unwrap().clone(),
            self.participant_aliases.lock().unwrap().clone(),
            self.discount_aliases.lock().unwrap().clone(),
        );
        let rollback = || {
            *self.product_aliases.lock().unwrap() = snapshot.0.clone();
            *self.participant_aliases.lock().unwrap() = snapshot.1.clone();
            *self.discount_aliases.lock().unwrap() = snapshot.2.clone();
        };
        let mut resolved = self.resolve(candidates);
        if let Some(change) = self.aliases_on_write.lock().unwrap().take() {
            change(&mut resolved);
        }
        let admission = match apply(&resolved) {
            Ok(admission) => admission,
            Err(error) => {
                rollback();
                return Err(RepositoryError::Unexpected(Box::new(error)));
            }
        };
        if let Some(event) = &admission.scale_event
            && let Err(error) = self.insert_event(event)
        {
            rollback();
            return Err(error);
        }
        if let Err(error) = self.store_ticket(&admission.ticket) {
            self.scale_events
                .lock()
                .unwrap()
                .retain(|stored| Some(stored) != admission.scale_event.as_ref());
            rollback();
            return Err(error);
        }
        self.record(&admission.action, &admission.events);
        Ok(admission.ticket)
    }

    async fn find_event(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        event_id: &str,
    ) -> Result<Option<ScaleEvent>, RepositoryError> {
        Ok(self.scale_events().into_iter().find(|event| {
            event.scale_id == scale_id
                && event.event_id == event_id
                && self
                    .ticket(event.ticket_id)
                    .is_some_and(|ticket| ticket.company_id() == company_id)
        }))
    }

    async fn record_event(
        &self,
        event: &ScaleEvent,
        ticket: Option<&Ticket>,
    ) -> Result<(), RepositoryError> {
        self.insert_event(event)?;
        if let Some(ticket) = ticket
            && let Err(error) = self.store_ticket(ticket)
        {
            self.scale_events
                .lock()
                .unwrap()
                .retain(|stored| stored != event);
            return Err(error);
        }
        Ok(())
    }

    async fn save(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.store_ticket(ticket)?;
        self.record(action, events);
        Ok(())
    }

    async fn report_presence(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
        decide: &Decide<'_>,
    ) -> Result<Option<PresenceVerdict>, UseCaseError> {
        let Some(ticket) =
            TicketRepository::find_by_external_id(self, company_id, scale_id, external_id).await?
        else {
            return Ok(None);
        };
        let verdict = decide(&ticket)?;
        self.update_ticket(ticket.id(), |stored| stored.apply_presence(&verdict.step));
        if let Some(action) = &verdict.action {
            self.record(action, &verdict.events);
        }
        Ok(Some(verdict))
    }

    async fn keep_scale_removal(
        &self,
        ticket: &Ticket,
        removal: &ScaleRemoval,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tickets = self.tickets.lock().unwrap();
        let Some(stored) = tickets.iter_mut().find(|stored| {
            stored.id() == ticket.id() && stored.company_id() == ticket.company_id()
        }) else {
            return Err(conflict());
        };
        if stored.version() != ticket.version() {
            return Err(conflict());
        }
        let (Some(user_id), Some(kept_at)) = (removal.kept_by_user_id(), removal.kept_at()) else {
            return Err(conflict());
        };
        if stored.keep_scale_removal(user_id, kept_at).is_err() {
            return Err(RepositoryError::Conflict(
                "weighing.ticket_scale_removals".to_string(),
            ));
        }
        *stored = stored.with_next_version();
        drop(tickets);
        self.record(action, &[]);
        Ok(())
    }

    async fn answer(
        &self,
        inbox: &InboxEntry,
        change: Option<StockAnswer<'_>>,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        if let Some(change) = change {
            if let Err(error) = self.store_ticket(change.ticket) {
                self.forget_entry(inbox);
                return Err(error);
            }
            self.record(change.action, &[]);
        }
        Ok(true)
    }

    async fn answer_reposts(
        &self,
        inbox: &InboxEntry,
        reposts: &[Admission],
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        for repost in reposts {
            if let Err(error) = self.store_ticket(&repost.ticket) {
                self.forget_entry(inbox);
                return Err(error);
            }
        }
        for repost in reposts {
            self.record(&repost.action, &repost.events);
        }
        Ok(true)
    }

    async fn purge(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tickets = self.tickets.lock().unwrap();
        if tickets.iter().any(|stored| {
            stored.id() == ticket.id()
                && stored.company_id() == ticket.company_id()
                && stored.stock().status().in_stock()
        }) {
            return Err(conflict());
        }
        let before = tickets.len();
        tickets.retain(|stored| {
            stored.id() != ticket.id() || stored.company_id() != ticket.company_id()
        });
        if tickets.len() == before {
            return Err(conflict());
        }
        drop(tickets);
        self.scale_events
            .lock()
            .unwrap()
            .retain(|event| event.ticket_id != ticket.id());
        self.record(action, &[]);
        Ok(())
    }

    async fn awaiting_complete(
        &self,
        after: Option<TicketKey>,
        limit: i64,
    ) -> Result<Vec<TicketKey>, RepositoryError> {
        let mut keys: Vec<TicketKey> = self
            .tickets()
            .iter()
            .filter(|ticket| {
                !ticket.is_removed()
                    && ticket.stock().status() == StockStatus::AwaitingLinks
                    && self.links_complete(ticket)
            })
            .map(|ticket| TicketKey {
                company_id: ticket.company_id(),
                id: ticket.id(),
                second_weighing_at: ticket.second_weighing_at(),
            })
            .filter(|key| {
                after.is_none_or(|after| {
                    (key.second_weighing_at, key.id) > (after.second_weighing_at, after.id)
                })
            })
            .collect();
        keys.sort_by_key(|key| (key.second_weighing_at, key.id));
        keys.truncate(usize::try_from(limit).unwrap());
        Ok(keys)
    }

    async fn awaiting_alerts(
        &self,
        arrived_before: DateTime<Utc>,
    ) -> Result<Vec<AwaitingScale>, RepositoryError> {
        let mut groups: BTreeMap<(Uuid, Uuid), Vec<Uuid>> = BTreeMap::new();
        for ticket in self.tickets() {
            if ticket.is_removed()
                || ticket.stock().status() != StockStatus::AwaitingLinks
                || ticket.created_at() > arrived_before
                || ticket
                    .stock()
                    .alerted_at()
                    .is_some_and(|alerted_at| alerted_at > arrived_before)
            {
                continue;
            }
            groups
                .entry((ticket.company_id(), ticket.scale_id()))
                .or_default()
                .push(ticket.id());
        }
        Ok(groups
            .into_iter()
            .filter_map(|((company_id, scale_id), mut ticket_ids)| {
                let scale = self.scale(scale_id)?;
                ticket_ids.sort();
                Some(AwaitingScale {
                    company_id,
                    scale_id,
                    scale_name: scale.name().to_string(),
                    responsible_user_id: scale.responsible_user_id(),
                    ticket_ids,
                })
            })
            .collect())
    }

    async fn mark_alerted(
        &self,
        ticket_ids: &[Uuid],
        at: DateTime<Utc>,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<(), RepositoryError> {
        for ticket in self.tickets.lock().unwrap().iter_mut() {
            if ticket_ids.contains(&ticket.id())
                && ticket.stock().status() == StockStatus::AwaitingLinks
            {
                ticket.mark_alerted(at);
                *ticket = ticket.with_next_version();
            }
        }
        self.record(action, std::slice::from_ref(event));
        Ok(())
    }
}
