mod harvest_repository;
mod movement_repository;
mod product_repository;
mod stock_balance_repository;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest};
use uuid::Uuid;

use crate::enterprise::entities::stock_balance::BalanceAddress;
use crate::enterprise::entities::{BalanceState, Harvest, Movement, Product};

#[derive(Default)]
pub(crate) struct State {
    pub(crate) products: Vec<Product>,
    pub(crate) harvests: Vec<Harvest>,
    pub(crate) movements: Vec<Movement>,
    pub(crate) balances: HashMap<BalanceAddress, BalanceState>,
    pub(crate) actions: Vec<ActionPerformed>,
    pub(crate) events: Vec<EventEnvelope>,
    pub(crate) inbox: Vec<InboxEntry>,
}

#[derive(Default)]
pub(crate) struct FakeInventory {
    state: Mutex<State>,
}

impl FakeInventory {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn add_product(&self, product: Product) {
        self.state().products.push(product);
    }

    pub(crate) fn add_harvest(&self, harvest: Harvest) {
        self.state().harvests.push(harvest);
    }

    pub(crate) fn set_balance(&self, address: BalanceAddress, quantity: i64, value: i64) {
        self.state()
            .balances
            .insert(address, BalanceState { quantity, value });
    }

    pub(crate) fn balance(&self, address: BalanceAddress) -> BalanceState {
        self.state()
            .balances
            .get(&address)
            .copied()
            .unwrap_or_default()
    }

    pub(crate) fn product(&self, id: Uuid) -> Option<Product> {
        self.state().products.iter().find(|p| p.id() == id).cloned()
    }

    pub(crate) fn harvest(&self, id: Uuid) -> Option<Harvest> {
        self.state().harvests.iter().find(|h| h.id() == id).cloned()
    }

    pub(crate) fn movements(&self) -> Vec<Movement> {
        self.state().movements.clone()
    }

    pub(crate) fn actions(&self) -> Vec<ActionPerformed> {
        self.state().actions.clone()
    }

    pub(crate) fn events(&self) -> Vec<EventEnvelope> {
        self.state().events.clone()
    }
}

impl State {
    pub(crate) fn record(&mut self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.push(action.clone());
        self.events.extend(events.iter().cloned());
    }
}

pub(crate) fn paginate<T: Clone>(items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let items = items
        .into_iter()
        .skip(page.offset() as usize)
        .take(page.limit() as usize)
        .collect();
    Page { items, total }
}
