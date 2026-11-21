use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::events::EventEnvelope;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeInventory, paginate};
use crate::application::repositories::{
    MovementAction, MovementFilter, MovementRepository, Outcome, Refusal,
};
use crate::enterprise::entities::{Movement, PricingError, price_lines};
use crate::enterprise::value_objects::MovementOrigin;

fn matches(movement: &Movement, company_id: Uuid, filter: &MovementFilter) -> bool {
    let line = movement.lines().iter().any(|l| {
        l.company_id == company_id
            && filter.product_id.is_none_or(|p| l.product_id == p)
            && filter.owner_id.is_none_or(|o| l.owner_id == Some(o))
            && filter.harvest_id.is_none_or(|h| l.harvest_id == Some(h))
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

#[async_trait]
impl MovementRepository for FakeInventory {
    async fn find_visible(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError> {
        Ok(self
            .state()
            .movements
            .iter()
            .find(|m| m.id() == id && m.touches(company_id))
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError> {
        let mut movements: Vec<Movement> = self
            .state()
            .movements
            .iter()
            .filter(|m| matches(m, company_id, filter))
            .cloned()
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
        events: &[EventEnvelope],
    ) -> Result<Outcome<Vec<Movement>>, RepositoryError> {
        let mut state = self.state();
        let grain: HashSet<Uuid> = state
            .products
            .iter()
            .filter(|p| p.category().is_grain())
            .map(|p| p.id())
            .collect();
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
        let action = action(&saved);
        state.record(&action, events);
        Ok(Outcome::Done(saved))
    }
}
