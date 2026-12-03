use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::{
    AlertEffects, AlertGroup, AliasRepository, CountAction, DiscountAliasFilter, NeedsAttention,
    Outcome, ParticipantAliasFilter, ProductAliasFilter, Refusal, Registered, ScaleRepository,
    TicketFilter, TicketFinish, TicketRepository, TicketTotals,
};
use crate::enterprise::entities::alias::ParticipantAliasParts;
use crate::enterprise::entities::{
    DiscountAlias, ParticipantAlias, ParticipantLink, ProductAlias, Scale, StockDecision,
    StockLinks, Ticket, TicketDraft,
};
use crate::enterprise::value_objects::{StockStatus, normalize_name};

#[derive(Default)]
struct State {
    scales: Vec<Scale>,
    tickets: Vec<Ticket>,
    participants: Vec<ParticipantAlias>,
    products: Vec<ProductAlias>,
    discounts: Vec<DiscountAlias>,
    actions: Vec<ActionPerformed>,
    events: Vec<EventEnvelope>,
    inbox: HashSet<(Uuid, &'static str)>,
}

#[derive(Clone, Default)]
pub(crate) struct FakeWeighing {
    state: Arc<Mutex<State>>,
}

fn page<T: Clone>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let items = items
        .into_iter()
        .skip(page.offset() as usize)
        .take(page.limit() as usize)
        .collect();
    Page { items, total }
}

fn matches_search(name: &str, search: &Option<String>) -> bool {
    search
        .as_deref()
        .is_none_or(|s| normalize_name(name).contains(&normalize_name(s)))
}

impl State {
    fn links(&self, ticket: &Ticket) -> StockLinks {
        StockLinks {
            product_id: ticket.product().and_then(|p| {
                self.products
                    .iter()
                    .find(|a| a.id() == p.alias_id)
                    .and_then(ProductAlias::product_id)
            }),
            participants: ticket
                .participants()
                .iter()
                .filter_map(|p| self.participants.iter().find(|a| a.id() == p.alias_id))
                .map(|a| ParticipantLink {
                    partner_type: a.partner_type(),
                    partner_id: a.partner_id(),
                    own_stock: a.own_stock(),
                })
                .collect(),
        }
    }

    fn record(&mut self, inbox: &InboxEntry) -> bool {
        self.inbox.insert((inbox.event_id, inbox.subscriber))
    }

    fn participant_alias(
        &mut self,
        draft: &TicketDraft,
        partner_type: PartnerType,
        external_id: &str,
        name: &str,
    ) -> Uuid {
        let found = self.participants.iter_mut().find(|a| {
            a.scale_id() == draft.scale_id()
                && a.partner_type() == partner_type
                && a.external_id() == external_id
        });
        if let Some(alias) = found {
            let renamed = ParticipantAlias::restore(ParticipantAliasParts {
                id: alias.id(),
                company_id: alias.company_id(),
                scale_id: alias.scale_id(),
                partner_type,
                external_id: external_id.into(),
                name: name.into(),
                partner_id: alias.partner_id(),
                own_stock: alias.own_stock(),
                created_at: alias.created_at(),
            })
            .unwrap();
            *alias = renamed;
            return alias.id();
        }
        let alias = ParticipantAlias::restore(ParticipantAliasParts {
            id: Uuid::now_v7(),
            company_id: draft.company_id(),
            scale_id: draft.scale_id(),
            partner_type,
            external_id: external_id.into(),
            name: name.into(),
            partner_id: None,
            own_stock: false,
            created_at: Utc::now(),
        })
        .unwrap();
        let id = alias.id();
        self.participants.push(alias);
        id
    }

    fn product_alias(&mut self, draft: &TicketDraft, external_id: &str, name: &str) -> Uuid {
        if let Some(alias) = self
            .products
            .iter_mut()
            .find(|a| a.scale_id() == draft.scale_id() && a.external_id() == external_id)
        {
            *alias = ProductAlias::restore(
                alias.id(),
                alias.company_id(),
                alias.scale_id(),
                external_id.into(),
                name.into(),
                alias.product_id(),
                alias.created_at(),
            );
            return alias.id();
        }
        let alias = ProductAlias::restore(
            Uuid::now_v7(),
            draft.company_id(),
            draft.scale_id(),
            external_id.into(),
            name.into(),
            None,
            Utc::now(),
        );
        let id = alias.id();
        self.products.push(alias);
        id
    }

    fn discount_alias(&mut self, draft: &TicketDraft, external_id: &str, name: &str) -> Uuid {
        if let Some(alias) = self
            .discounts
            .iter_mut()
            .find(|a| a.scale_id() == draft.scale_id() && a.external_id() == external_id)
        {
            *alias = DiscountAlias::restore(
                alias.id(),
                alias.company_id(),
                alias.scale_id(),
                external_id.into(),
                name.into(),
                alias.created_at(),
            );
            return alias.id();
        }
        let alias = DiscountAlias::restore(
            Uuid::now_v7(),
            draft.company_id(),
            draft.scale_id(),
            external_id.into(),
            name.into(),
            Utc::now(),
        );
        let id = alias.id();
        self.discounts.push(alias);
        id
    }
}

impl FakeWeighing {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn add_scale(&self, scale: Scale) -> Scale {
        self.state().scales.push(scale.clone());
        scale
    }

    pub(crate) fn add_ticket(&self, ticket: Ticket) -> Ticket {
        self.state().tickets.push(ticket.clone());
        ticket
    }

    pub(crate) fn scale(&self, id: Uuid) -> Option<Scale> {
        self.state().scales.iter().find(|s| s.id() == id).cloned()
    }

    pub(crate) fn ticket(&self, id: Uuid) -> Option<Ticket> {
        self.state().tickets.iter().find(|t| t.id() == id).cloned()
    }

    pub(crate) fn participant_aliases(&self) -> Vec<ParticipantAlias> {
        self.state().participants.clone()
    }

    pub(crate) fn product_aliases(&self) -> Vec<ProductAlias> {
        self.state().products.clone()
    }

    pub(crate) fn discount_aliases(&self) -> Vec<DiscountAlias> {
        self.state().discounts.clone()
    }

    pub(crate) fn link_product(&self, external_id: &str, product_id: Option<Uuid>) {
        let mut state = self.state();
        for alias in state.products.iter_mut() {
            if alias.external_id() == external_id {
                alias.link(product_id);
            }
        }
    }

    pub(crate) fn link_participant(
        &self,
        partner_type: PartnerType,
        partner_id: Option<Uuid>,
        own_stock: bool,
    ) {
        let mut state = self.state();
        for alias in state.participants.iter_mut() {
            if alias.partner_type() == partner_type {
                alias.link(partner_id, own_stock).unwrap();
            }
        }
    }

    pub(crate) fn add_linked_product_alias(
        &self,
        ticket: &Ticket,
        alias_id: Uuid,
        product_id: Option<Uuid>,
    ) {
        self.state().products.push(ProductAlias::restore(
            alias_id,
            ticket.company_id(),
            ticket.scale_id(),
            alias_id.to_string(),
            "PRODUTO".into(),
            product_id,
            Utc::now(),
        ));
    }

    pub(crate) fn set_status(&self, id: Uuid, change: impl FnOnce(&mut Ticket)) {
        let mut state = self.state();
        if let Some(ticket) = state.tickets.iter_mut().find(|t| t.id() == id) {
            change(ticket);
        }
    }

    pub(crate) fn actions(&self) -> Vec<ActionPerformed> {
        self.state().actions.clone()
    }

    pub(crate) fn events(&self) -> Vec<EventEnvelope> {
        self.state().events.clone()
    }

    pub(crate) fn event_types(&self) -> Vec<String> {
        self.state()
            .events
            .iter()
            .map(|e| e.event_type.clone())
            .collect()
    }

    pub(crate) fn inbox_len(&self) -> usize {
        self.state().inbox.len()
    }
}

#[async_trait]
impl ScaleRepository for FakeWeighing {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError> {
        Ok(self
            .state()
            .scales
            .iter()
            .find(|s| s.company_id() == company_id && s.id() == id && s.deleted_at().is_none())
            .cloned())
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError> {
        Ok(self
            .state()
            .scales
            .iter()
            .find(|s| s.company_id() == company_id && s.id() == id)
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        request: &PageRequest,
    ) -> Result<Page<Scale>, RepositoryError> {
        let mut items: Vec<Scale> = self
            .state()
            .scales
            .iter()
            .filter(|s| s.company_id() == company_id && s.deleted_at().is_none())
            .cloned()
            .collect();
        items.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(page(items, request))
    }

    async fn register(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.scales.iter().any(|s| {
            s.company_id() == scale.company_id()
                && s.name() == scale.name()
                && s.deleted_at().is_none()
        }) {
            return Ok(Outcome::Refused(Refusal::ScaleNameInUse));
        }
        state.scales.push(scale.clone());
        state.actions.push(action.clone());
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.scales.iter().any(|s| {
            s.id() != scale.id()
                && s.company_id() == scale.company_id()
                && s.name() == scale.name()
                && s.deleted_at().is_none()
        }) {
            return Ok(Outcome::Refused(Refusal::ScaleNameInUse));
        }
        let Some(stored) = state
            .scales
            .iter_mut()
            .find(|s| s.id() == scale.id() && s.deleted_at().is_none())
        else {
            return Ok(Outcome::Refused(Refusal::ScaleNotFound));
        };
        *stored = scale.clone();
        state.actions.push(action.clone());
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.tickets.iter().any(|t| t.scale_id() == scale.id()) {
            return Ok(Outcome::Refused(Refusal::ScaleHasTickets));
        }
        let before = state.scales.len();
        state.scales.retain(|s| s.id() != scale.id());
        if state.scales.len() == before {
            return Ok(Outcome::Refused(Refusal::ScaleNotFound));
        }
        state.participants.retain(|a| a.scale_id() != scale.id());
        state.products.retain(|a| a.scale_id() != scale.id());
        state.discounts.retain(|a| a.scale_id() != scale.id());
        state.actions.push(action.clone());
        Ok(Outcome::Done(()))
    }
}

#[async_trait]
impl TicketRepository for FakeWeighing {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(self
            .state()
            .tickets
            .iter()
            .find(|t| t.company_id() == company_id && t.id() == id && t.deleted_at().is_none())
            .cloned())
    }

    async fn find_with_links(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Ticket, StockLinks)>, RepositoryError> {
        let state = self.state();
        Ok(state
            .tickets
            .iter()
            .find(|t| t.company_id() == company_id && t.id() == id && t.deleted_at().is_none())
            .map(|t| (t.clone(), state.links(t))))
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Ticket, StockLinks)>, RepositoryError> {
        let state = self.state();
        Ok(state
            .tickets
            .iter()
            .find(|t| t.company_id() == company_id && t.id() == id)
            .map(|t| (t.clone(), state.links(t))))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TicketFilter,
        request: &PageRequest,
    ) -> Result<Page<Ticket>, RepositoryError> {
        let state = self.state();
        let mut items: Vec<Ticket> = state
            .tickets
            .iter()
            .filter(|t| t.company_id() == company_id && t.deleted_at().is_none())
            .filter(|t| filter.scale_id.is_none_or(|id| t.scale_id() == id))
            .filter(|t| filter.from.is_none_or(|at| t.second_weighing_at() >= at))
            .filter(|t| filter.to.is_none_or(|at| t.second_weighing_at() < at))
            .filter(|t| filter.direction.is_none_or(|d| t.direction() == d))
            .filter(|t| {
                filter.stock_status.is_empty() || filter.stock_status.contains(&t.stock().status)
            })
            .filter(|t| {
                filter
                    .scale_code
                    .as_deref()
                    .is_none_or(|c| t.scale_code() == c)
            })
            .filter(|t| {
                filter
                    .product_alias_id
                    .is_none_or(|id| t.product().is_some_and(|p| p.alias_id == id))
            })
            .filter(|t| {
                filter
                    .participant_alias_id
                    .is_none_or(|id| t.participants().iter().any(|p| p.alias_id == id))
            })
            .filter(|t| {
                filter
                    .product_id
                    .is_none_or(|id| state.links(t).product_id == Some(id))
            })
            .filter(|t| {
                filter.partner_id.is_none_or(|id| {
                    state.links(t).participants.iter().any(|l| {
                        l.partner_id == Some(id)
                            && filter.partner_type.is_none_or(|pt| l.partner_type == pt)
                    })
                })
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| {
            (b.second_weighing_at(), b.id()).cmp(&(a.second_weighing_at(), a.id()))
        });
        Ok(page(items, request))
    }

    async fn totals_between(
        &self,
        company_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<TicketTotals>, RepositoryError> {
        let state = self.state();
        let mut groups: Vec<TicketTotals> = Vec::new();
        for ticket in state.tickets.iter().filter(|t| {
            t.company_id() == company_id
                && t.deleted_at().is_none()
                && t.second_weighing_at() >= from
                && t.second_weighing_at() < to
        }) {
            let product_id = state.links(ticket).product_id;
            let key = (ticket.direction(), ticket.third_party(), product_id);
            match groups
                .iter_mut()
                .find(|g| (g.direction, g.third_party, g.product_id) == key)
            {
                Some(group) => {
                    group.count += 1;
                    group.net_weight_kg += i64::from(ticket.net_weight_kg());
                }
                None => groups.push(TicketTotals {
                    direction: key.0,
                    third_party: key.1,
                    product_id: key.2,
                    count: 1,
                    net_weight_kg: i64::from(ticket.net_weight_kg()),
                }),
            }
        }
        Ok(groups)
    }

    async fn needs_attention(&self, company_id: Uuid) -> Result<NeedsAttention, RepositoryError> {
        let state = self.state();
        let count = |status: StockStatus| {
            state
                .tickets
                .iter()
                .filter(|t| {
                    t.company_id() == company_id
                        && t.deleted_at().is_none()
                        && t.stock().status == status
                })
                .count() as i64
        };
        Ok(NeedsAttention {
            awaiting_links: count(StockStatus::AwaitingLinks),
            rejected: count(StockStatus::Rejected),
        })
    }

    async fn register(
        &self,
        draft: &TicketDraft,
        finish: TicketFinish,
    ) -> Result<Outcome<Registered>, RepositoryError> {
        let mut state = self.state();
        if !state.scales.iter().any(|s| {
            s.company_id() == draft.company_id()
                && s.id() == draft.scale_id()
                && s.deleted_at().is_none()
        }) {
            return Ok(Outcome::Refused(Refusal::ScaleNotFound));
        }
        if let Some(existing) = state
            .tickets
            .iter()
            .find(|t| t.scale_id() == draft.scale_id() && t.external_id() == draft.external_id())
        {
            return Ok(Outcome::Done(Registered::Existing(existing.clone())));
        }
        let product = draft
            .product()
            .cloned()
            .map(|p| state.product_alias(draft, &p.external_id, &p.name));
        let mut participants: Vec<_> = draft.participants().to_vec();
        participants.sort_by(|a, b| {
            (a.partner_type.as_str(), &a.external_id)
                .cmp(&(b.partner_type.as_str(), &b.external_id))
        });
        let participant_ids: HashMap<PartnerType, Uuid> = participants
            .iter()
            .map(|p| {
                (
                    p.partner_type,
                    state.participant_alias(draft, p.partner_type, &p.external_id, &p.name),
                )
            })
            .collect();
        let discount_ids: HashMap<String, Uuid> = draft
            .discounts()
            .to_vec()
            .iter()
            .map(|d| {
                (
                    d.external_id.clone(),
                    state.discount_alias(draft, &d.external_id, &d.name),
                )
            })
            .collect();
        let mut ticket = draft
            .resolve(product, &participant_ids, &discount_ids)
            .map_err(|e| RepositoryError::Unexpected(Box::new(e)))?;
        let links = state.links(&ticket);
        let (action, events) = finish(&mut ticket, &links);
        state.tickets.push(ticket.clone());
        state.actions.push(action);
        state.events.extend(events);
        Ok(Outcome::Done(Registered::Created(ticket)))
    }

    async fn save_stock(
        &self,
        ticket: &Ticket,
        expected: StockStatus,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if let Some(inbox) = inbox
            && !state.record(inbox)
        {
            return Ok(false);
        }
        let Some(stored) = state.tickets.iter_mut().find(|t| {
            t.id() == ticket.id()
                && t.company_id() == ticket.company_id()
                && t.stock().status == expected
                && t.deleted_at().is_none()
        }) else {
            return Ok(false);
        };
        *stored = ticket.clone();
        state.actions.push(action.clone());
        state.events.extend(events.iter().cloned());
        Ok(true)
    }

    async fn skip(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.state().record(inbox);
        Ok(())
    }

    async fn remove(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        let Some(stored) = state
            .tickets
            .iter_mut()
            .find(|t| t.id() == ticket.id() && t.deleted_at().is_none())
        else {
            return Ok(Outcome::Refused(Refusal::TicketNotFound));
        };
        if stored.stock().status.in_stock() {
            return Ok(Outcome::Refused(Refusal::TicketInStock));
        }
        *stored = ticket.clone();
        state.actions.push(action.clone());
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        let Some(index) = state.tickets.iter().position(|t| t.id() == ticket.id()) else {
            return Ok(Outcome::Refused(Refusal::TicketNotFound));
        };
        if state.tickets[index].stock().status.in_stock() {
            return Ok(Outcome::Refused(Refusal::TicketInStock));
        }
        state.tickets.remove(index);
        state.actions.push(action.clone());
        Ok(Outcome::Done(()))
    }

    async fn ready_for_stock(&self, limit: i64) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
        let state = self.state();
        let mut ready: Vec<&Ticket> = state
            .tickets
            .iter()
            .filter(|t| t.deleted_at().is_none() && t.stock().status == StockStatus::AwaitingLinks)
            .filter(|t| matches!(t.decide(&state.links(t)), StockDecision::Requested(_)))
            .collect();
        ready.sort_by_key(|t| (t.second_weighing_at(), t.id()));
        Ok(ready
            .into_iter()
            .take(limit as usize)
            .map(|t| (t.company_id(), t.id()))
            .collect())
    }

    async fn alert_groups(&self, now: DateTime<Utc>) -> Result<Vec<AlertGroup>, RepositoryError> {
        let state = self.state();
        let limit = now - Duration::hours(24);
        let mut groups: Vec<AlertGroup> = Vec::new();
        for ticket in state.tickets.iter().filter(|t| {
            t.deleted_at().is_none()
                && t.stock().status == StockStatus::AwaitingLinks
                && t.created_at() < limit
                && t.stock().alerted_at.is_none_or(|at| at <= limit)
        }) {
            if let Some(group) = groups.iter_mut().find(|g| g.scale_id == ticket.scale_id()) {
                group.ticket_ids.push(ticket.id());
                continue;
            }
            let Some(scale) = state.scales.iter().find(|s| s.id() == ticket.scale_id()) else {
                continue;
            };
            groups.push(AlertGroup {
                company_id: ticket.company_id(),
                scale_id: scale.id(),
                scale_name: scale.name().to_string(),
                responsible_user_id: scale.responsible_user_id(),
                ticket_ids: vec![ticket.id()],
            });
        }
        Ok(groups)
    }

    async fn alert(
        &self,
        group: &AlertGroup,
        now: DateTime<Utc>,
        effects: AlertEffects,
    ) -> Result<u64, RepositoryError> {
        let mut state = self.state();
        let limit = now - Duration::hours(24);
        let mut count = 0;
        for ticket in state.tickets.iter_mut().filter(|t| {
            group.ticket_ids.contains(&t.id())
                && t.deleted_at().is_none()
                && t.stock().status == StockStatus::AwaitingLinks
                && t.stock().alerted_at.is_none_or(|at| at <= limit)
        }) {
            ticket.mark_alerted(now);
            count += 1;
        }
        if count == 0 {
            return Ok(0);
        }
        let (action, events) = effects(count);
        state.actions.push(action);
        state.events.extend(events);
        Ok(count)
    }
}

#[async_trait]
impl AliasRepository for FakeWeighing {
    async fn find_participant(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError> {
        Ok(self
            .state()
            .participants
            .iter()
            .find(|a| a.company_id() == company_id && a.id() == id)
            .cloned())
    }

    async fn list_participants(
        &self,
        company_id: Uuid,
        filter: &ParticipantAliasFilter,
        request: &PageRequest,
    ) -> Result<Page<ParticipantAlias>, RepositoryError> {
        let mut items: Vec<ParticipantAlias> = self
            .state()
            .participants
            .iter()
            .filter(|a| a.company_id() == company_id)
            .filter(|a| filter.scale_id.is_none_or(|id| a.scale_id() == id))
            .filter(|a| filter.partner_type.is_none_or(|t| a.partner_type() == t))
            .filter(|a| {
                filter
                    .linked
                    .is_none_or(|l| (a.partner_id().is_some() || a.own_stock()) == l)
            })
            .filter(|a| {
                filter
                    .partner_id
                    .is_none_or(|id| a.partner_id() == Some(id))
            })
            .filter(|a| matches_search(a.name(), &filter.search))
            .cloned()
            .collect();
        items.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(page(items, request))
    }

    async fn update_participant(
        &self,
        alias: &ParticipantAlias,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let Some(stored) = state.participants.iter_mut().find(|a| a.id() == alias.id()) else {
            return Ok(false);
        };
        *stored = alias.clone();
        state.actions.push(action.clone());
        Ok(true)
    }

    async fn unlink_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: CountAction,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut state = self.state();
        if !state.record(inbox) {
            return Ok(None);
        }
        let mut count = 0;
        for alias in state
            .participants
            .iter_mut()
            .filter(|a| a.company_id() == company_id && a.partner_id() == Some(partner_id))
        {
            alias.link(None, false).unwrap();
            count += 1;
        }
        state.actions.push(action(count));
        Ok(Some(count))
    }

    async fn find_product(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError> {
        Ok(self
            .state()
            .products
            .iter()
            .find(|a| a.company_id() == company_id && a.id() == id)
            .cloned())
    }

    async fn list_products(
        &self,
        company_id: Uuid,
        filter: &ProductAliasFilter,
        request: &PageRequest,
    ) -> Result<Page<ProductAlias>, RepositoryError> {
        let mut items: Vec<ProductAlias> = self
            .state()
            .products
            .iter()
            .filter(|a| a.company_id() == company_id)
            .filter(|a| filter.scale_id.is_none_or(|id| a.scale_id() == id))
            .filter(|a| filter.linked.is_none_or(|l| a.product_id().is_some() == l))
            .filter(|a| {
                filter
                    .product_id
                    .is_none_or(|id| a.product_id() == Some(id))
            })
            .filter(|a| matches_search(a.name(), &filter.search))
            .cloned()
            .collect();
        items.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(page(items, request))
    }

    async fn update_product(
        &self,
        alias: &ProductAlias,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let Some(stored) = state.products.iter_mut().find(|a| a.id() == alias.id()) else {
            return Ok(false);
        };
        *stored = alias.clone();
        state.actions.push(action.clone());
        Ok(true)
    }

    async fn unlink_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        action: CountAction,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut state = self.state();
        if !state.record(inbox) {
            return Ok(None);
        }
        let mut count = 0;
        for alias in state
            .products
            .iter_mut()
            .filter(|a| a.company_id() == company_id && a.product_id() == Some(product_id))
        {
            alias.link(None);
            count += 1;
        }
        state.actions.push(action(count));
        Ok(Some(count))
    }

    async fn find_discount(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        Ok(self
            .state()
            .discounts
            .iter()
            .find(|a| a.company_id() == company_id && a.id() == id)
            .cloned())
    }

    async fn list_discounts(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        request: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError> {
        let mut items: Vec<DiscountAlias> = self
            .state()
            .discounts
            .iter()
            .filter(|a| a.company_id() == company_id)
            .filter(|a| filter.scale_id.is_none_or(|id| a.scale_id() == id))
            .filter(|a| matches_search(a.name(), &filter.search))
            .cloned()
            .collect();
        items.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(page(items, request))
    }
}
