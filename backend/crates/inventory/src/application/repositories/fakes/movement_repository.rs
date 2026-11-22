use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::events::{EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeInventory, paginate};
use crate::application::repositories::{
    MovementAction, MovementEvents, MovementFilter, MovementRepository, Outcome, Refusal,
    WriteExtra,
};
use crate::enterprise::entities::stock_balance::pick_outbound_harvest;
use crate::enterprise::entities::{Movement, PricingError, price_lines};
use crate::enterprise::value_objects::MovementOrigin;

fn matches(movement: &Movement, company_id: Uuid, filter: &MovementFilter) -> bool {
    let line = movement.lines().iter().any(|l| {
        l.company_id == company_id
            && filter.product_id.is_none_or(|p| l.product_id == p)
            && filter.owner_id.is_none_or(|o| l.owner_id == Some(o))
            && filter.harvest_id.is_none_or(|h| l.harvest_id == Some(h))
            && (!filter.own_stock || l.owner_id.is_none())
    });
    line && filter.kind.is_none_or(|k| movement.kind() == k)
        && filter
            .used_in_harvest_id
            .is_none_or(|h| movement.used_in_harvest_id() == Some(h))
        && filter
            .origin
            .as_deref()
            .is_none_or(|o| movement.origin().as_str() == o)
        && filter
            .origin_id
            .is_none_or(|id| movement.origin().id() == Some(id))
        && filter.from.is_none_or(|f| movement.occurred_at() >= f)
        && filter.to.is_none_or(|t| movement.occurred_at() < t)
}

fn with_reversal(movements: &[Movement], movement: &Movement) -> Movement {
    let reversed_by = movements
        .iter()
        .find(|r| r.origin() == MovementOrigin::Reversal(movement.id()))
        .map(Movement::id);
    movement.clone().with_reversed_by(reversed_by)
}

#[async_trait]
impl MovementRepository for FakeInventory {
    async fn find_visible(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError> {
        let state = self.state();
        Ok(state
            .movements
            .iter()
            .find(|m| m.id() == id && m.touches(company_id))
            .map(|m| with_reversal(&state.movements, m)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError> {
        let state = self.state();
        let mut movements: Vec<Movement> = state
            .movements
            .iter()
            .filter(|m| matches(m, company_id, filter))
            .map(|m| with_reversal(&state.movements, m))
            .collect();
        movements.sort_by_key(|m| std::cmp::Reverse((m.created_at(), m.id())));
        Ok(paginate(movements, page))
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: MovementOrigin,
    ) -> Result<Vec<Movement>, RepositoryError> {
        Ok(self
            .state()
            .movements
            .iter()
            .filter(|m| m.company_id() == company_id && m.origin() == origin)
            .cloned()
            .collect())
    }

    async fn find_reversal(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(self
            .state()
            .movements
            .iter()
            .find(|m| {
                m.company_id() == company_id && m.origin() == MovementOrigin::Reversal(movement_id)
            })
            .map(Movement::id))
    }

    async fn answer(
        &self,
        events: &[EventEnvelope],
        inbox: &InboxEntry,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.inbox.contains(inbox) {
            return Ok(Outcome::Refused(Refusal::AlreadyProcessed));
        }
        state.inbox.push(inbox.clone());
        state.events.extend(events.iter().cloned());
        Ok(Outcome::Done(()))
    }

    async fn is_reversed(&self, movement_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self
            .state()
            .movements
            .iter()
            .any(|m| m.origin() == MovementOrigin::Reversal(movement_id)))
    }

    async fn register(
        &self,
        movements: Vec<Movement>,
        action: MovementAction,
        events: MovementEvents,
        extra: WriteExtra,
    ) -> Result<Outcome<Vec<Movement>>, RepositoryError> {
        let mut movements = movements;
        let mut state = self.state();
        if let Some(entry) = &extra.inbox
            && state.inbox.contains(entry)
        {
            return Ok(Outcome::Refused(Refusal::AlreadyProcessed));
        }
        let grain: HashSet<Uuid> = state
            .products
            .iter()
            .filter(|p| p.category().is_grain())
            .map(|p| p.id())
            .collect();
        if let (Some(choice), Some(first)) = (extra.harvest_choice, movements.first_mut())
            && let Some(line) = first.lines().first().cloned()
            && line.harvest_id.is_none()
            && line.quantity < 0
        {
            let candidates: Vec<(Uuid, chrono::NaiveDate)> = state
                .harvests
                .iter()
                .filter(|h| {
                    h.company_id() == line.company_id
                        && h.crop() == choice.crop
                        && h.deleted_at().is_none()
                        && h.starts_on() <= choice.date
                })
                .map(|h| (h.id(), h.starts_on()))
                .collect();
            let quantities: HashMap<Option<Uuid>, i64> = state
                .balances
                .iter()
                .filter(|(a, _)| {
                    a.company_id == line.company_id
                        && a.product_id == line.product_id
                        && a.owner_id == line.owner_id
                })
                .map(|(a, b)| (a.harvest_id, b.quantity))
                .collect();
            match pick_outbound_harvest(
                &candidates,
                &quantities,
                -line.quantity,
                grain.contains(&line.product_id),
            ) {
                Some(harvest_id) => first.assign_harvest(harvest_id),
                None => return Ok(Outcome::Refused(Refusal::InsufficientStock)),
            }
        }
        let mut balances = state.balances.clone();
        let mut saved = Vec::with_capacity(movements.len());
        for mut movement in movements {
            if let MovementOrigin::Reversal(id) = movement.origin()
                && state
                    .movements
                    .iter()
                    .any(|m| m.origin() == MovementOrigin::Reversal(id))
            {
                return Ok(Outcome::Refused(Refusal::NotReversible));
            }
            let priced = match price_lines(&mut movement, &balances, &grain) {
                Ok(priced) => priced,
                Err(PricingError::InsufficientStock) => {
                    return Ok(Outcome::Refused(Refusal::InsufficientStock));
                }
                Err(PricingError::TooLarge) => return Ok(Outcome::Refused(Refusal::TooLarge)),
            };
            for line in priced {
                let balance = balances.entry(line.address).or_default();
                balance.quantity += line.quantity;
                balance.value = if line.quantity > 0 {
                    balance.value + line.cost
                } else if balance.quantity == 0 {
                    0
                } else {
                    (balance.value - line.cost).max(0)
                };
            }
            saved.push(movement);
        }
        state.balances = balances;
        state.movements.extend(saved.iter().cloned());
        let events = events(&saved);
        state.actions.extend(action(&saved));
        state.events.extend(events);
        state.inbox.extend(extra.inbox);
        Ok(Outcome::Done(saved))
    }
}
