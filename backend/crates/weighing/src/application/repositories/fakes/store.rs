use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, Event, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::Attempt;
use uuid::Uuid;

use crate::application::ports::note_supplies::TicketNote;
use crate::application::repositories::traits::open_ticket_repository::OpenTicketEntry;
use crate::application::repositories::traits::ticket_repository::{
    CoveringExit, ScaleEvent, TicketAliases,
};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_redo::ScaleRedo;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::awaiting_alert::{AlertReason, AlertStatus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeAlert {
    pub ticket_id: Uuid,
    pub scale_id: Uuid,
    pub status: AlertStatus,
    pub reason: AlertReason,
    pub catch_up_id: Option<String>,
    pub due_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub settled_at: Option<DateTime<Utc>>,
}

type AliasesOnWrite = Box<dyn FnOnce(&mut TicketAliases) + Send>;

#[derive(Default)]
pub struct FakeStore {
    pub(super) scales: Mutex<Vec<Scale>>,
    pub(super) tickets: Mutex<Vec<Ticket>>,
    pub(super) participant_aliases: Mutex<Vec<ParticipantAlias>>,
    pub(super) product_aliases: Mutex<Vec<ProductAlias>>,
    pub(super) discount_aliases: Mutex<Vec<DiscountAlias>>,
    pub(super) aliases_on_write: Mutex<Option<AliasesOnWrite>>,
    /// Tickets whose `save` fails as the database would (not a conflict).
    pub(super) failing_saves: Mutex<HashSet<Uuid>>,
    pub(super) scale_events: Mutex<Vec<ScaleEvent>>,
    pub(super) alerts: Arc<Mutex<Vec<FakeAlert>>>,
    pub(super) actions: Arc<Mutex<Vec<ActionPerformed>>>,
    pub(super) events: Arc<Mutex<Vec<EventEnvelope>>>,
    pub(super) auto_summaries: Mutex<HashSet<(Uuid, NaiveDate)>>,
    pub(super) redos: Mutex<Vec<ScaleRedo>>,
    pub(super) manual_counters: Mutex<std::collections::HashMap<Uuid, i64>>,
    pub(super) attempts: Mutex<Vec<(Attempt, Uuid)>>,
    pub(super) covered: Mutex<std::collections::HashMap<Uuid, (Uuid, String)>>,
    pub(super) supplies: Mutex<std::collections::HashMap<Uuid, TicketNote>>,
    pub(super) exits: Mutex<Vec<CoveringExit>>,
    pub(super) open_tickets: Mutex<Vec<OpenTicketEntry>>,
    pub(super) open_tickets_reports: Mutex<std::collections::HashMap<Uuid, DateTime<Utc>>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeStore {
    pub fn redos(&self) -> Vec<ScaleRedo> {
        self.redos.lock().unwrap().clone()
    }

    pub fn with_scale(self, scale: Scale) -> Self {
        self.scales.lock().unwrap().push(scale);
        self
    }

    pub fn with_participant_alias(self, alias: ParticipantAlias) -> Self {
        self.participant_aliases.lock().unwrap().push(alias);
        self
    }

    pub fn with_product_alias(self, alias: ProductAlias) -> Self {
        self.product_aliases.lock().unwrap().push(alias);
        self
    }

    pub fn change_aliases_on_write(
        &self,
        change: impl FnOnce(&mut TicketAliases) + Send + 'static,
    ) {
        *self.aliases_on_write.lock().unwrap() = Some(Box::new(change));
    }

    pub fn failing_saves_clear_for_test(&self) {
        self.failing_saves.lock().unwrap().clear();
    }

    pub fn fail_saves_of(&self, ticket_id: Uuid) {
        self.failing_saves.lock().unwrap().insert(ticket_id);
    }

    pub fn scale(&self, id: Uuid) -> Option<Scale> {
        self.scales
            .lock()
            .unwrap()
            .iter()
            .find(|scale| scale.id() == id)
            .cloned()
    }

    pub fn ticket(&self, id: Uuid) -> Option<Ticket> {
        self.tickets
            .lock()
            .unwrap()
            .iter()
            .find(|ticket| ticket.id() == id)
            .cloned()
    }

    pub fn tickets(&self) -> Vec<Ticket> {
        self.tickets.lock().unwrap().clone()
    }

    pub fn participant_alias(&self, id: Uuid) -> Option<ParticipantAlias> {
        self.participant_aliases
            .lock()
            .unwrap()
            .iter()
            .find(|alias| alias.id() == id)
            .cloned()
    }

    pub fn participant_aliases(&self) -> Vec<ParticipantAlias> {
        self.participant_aliases.lock().unwrap().clone()
    }

    pub fn product_alias(&self, id: Uuid) -> Option<ProductAlias> {
        self.product_aliases
            .lock()
            .unwrap()
            .iter()
            .find(|alias| alias.id() == id)
            .cloned()
    }

    pub fn product_aliases(&self) -> Vec<ProductAlias> {
        self.product_aliases.lock().unwrap().clone()
    }

    pub fn discount_aliases(&self) -> Vec<DiscountAlias> {
        self.discount_aliases.lock().unwrap().clone()
    }

    pub fn alerts(&self) -> Vec<FakeAlert> {
        self.alerts.lock().unwrap().clone()
    }

    pub fn scale_events(&self) -> Vec<ScaleEvent> {
        self.scale_events.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn published<E: Event>(&self) -> Vec<E> {
        self.events()
            .iter()
            .filter(|event| event.event_type == E::TYPE)
            .map(|event| event.decode().unwrap())
            .collect()
    }

    pub fn add_scale(&self, scale: Scale) {
        self.scales.lock().unwrap().push(scale);
    }

    pub fn add_participant_alias(&self, alias: ParticipantAlias) {
        self.participant_aliases.lock().unwrap().push(alias);
    }

    pub fn add_product_alias(&self, alias: ProductAlias) {
        self.product_aliases.lock().unwrap().push(alias);
    }

    pub fn add_discount_alias(&self, alias: DiscountAlias) {
        self.discount_aliases.lock().unwrap().push(alias);
    }

    pub fn update_scale(&self, id: Uuid, change: impl FnOnce(&mut Scale)) {
        let mut scales = self.scales.lock().unwrap();
        let scale = scales.iter_mut().find(|scale| scale.id() == id).unwrap();
        change(scale);
    }

    pub fn cover_ticket_with(&self, manual_ticket_id: Uuid, id: Uuid, code: &str) {
        self.covered
            .lock()
            .unwrap()
            .insert(manual_ticket_id, (id, code.to_string()));
    }

    /// The ticket's note has a purchase of supplies in the stock.
    pub fn tie_to_supplies(&self, ticket_id: Uuid, number: &str) {
        let note = TicketNote {
            id: Uuid::now_v7(),
            number: number.to_string(),
        };
        self.supplies.lock().unwrap().insert(ticket_id, note);
    }

    pub fn untie(&self, ticket_id: Uuid) {
        self.supplies.lock().unwrap().remove(&ticket_id);
    }

    pub fn add_exit(&self, exit: CoveringExit) {
        self.exits.lock().unwrap().push(exit);
    }

    pub fn update_ticket(&self, id: Uuid, change: impl FnOnce(&mut Ticket)) {
        let mut tickets = self.tickets.lock().unwrap();
        let ticket = tickets.iter_mut().find(|ticket| ticket.id() == id).unwrap();
        change(ticket);
    }

    pub fn update_participant_alias(&self, id: Uuid, change: impl FnOnce(&mut ParticipantAlias)) {
        let mut aliases = self.participant_aliases.lock().unwrap();
        let alias = aliases.iter_mut().find(|alias| alias.id() == id).unwrap();
        change(alias);
    }

    pub fn update_product_alias(&self, id: Uuid, change: impl FnOnce(&mut ProductAlias)) {
        let mut aliases = self.product_aliases.lock().unwrap();
        let alias = aliases.iter_mut().find(|alias| alias.id() == id).unwrap();
        change(alias);
    }

    pub fn forget_writes(&self) {
        self.actions.lock().unwrap().clear();
        self.events.lock().unwrap().clear();
    }

    pub(super) fn record(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend(events.iter().cloned());
    }

    pub(super) fn insert_event(&self, event: &ScaleEvent) -> Result<(), RepositoryError> {
        let mut events = self.scale_events.lock().unwrap();
        if events
            .iter()
            .any(|stored| stored.scale_id == event.scale_id && stored.event_id == event.event_id)
        {
            return Err(RepositoryError::Conflict("scale_events_pkey".to_string()));
        }
        events.push(event.clone());
        Ok(())
    }

    pub(super) fn first_entry(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }

    pub(super) fn forget_entry(&self, entry: &InboxEntry) {
        self.inbox
            .lock()
            .unwrap()
            .remove(&(entry.event_id, entry.subscriber));
    }
}
