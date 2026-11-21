mod accounts;
mod operations;
mod reads;
mod titles;

pub(crate) use operations::SettingsChangedBeforeCommit;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{Outcome, Refusal, TitleChange};
use crate::enterprise::entities::{
    Account, BoardPrice, Category, Freight, InputPurchase, Purchase, Sale, Settings, Settlement,
    Title, Transaction, Withdrawal,
};

#[derive(Default)]
pub(crate) struct State {
    pub(crate) accounts: Vec<Account>,
    pub(crate) transactions: Vec<Transaction>,
    pub(crate) categories: Vec<Category>,
    pub(crate) titles: Vec<Title>,
    pub(crate) settlements: Vec<Settlement>,
    pub(crate) settings: HashMap<Uuid, Settings>,
    pub(crate) board_prices: Vec<BoardPrice>,
    pub(crate) purchases: Vec<Purchase>,
    pub(crate) sales: Vec<Sale>,
    pub(crate) withdrawals: Vec<Withdrawal>,
    pub(crate) input_purchases: Vec<InputPurchase>,
    pub(crate) freights: Vec<Freight>,
    pub(crate) inbox: HashSet<(Uuid, &'static str)>,
    pub(crate) actions: Vec<ActionPerformed>,
    pub(crate) events: Vec<EventEnvelope>,
}

#[derive(Default)]
pub(crate) struct FakeFinance {
    state: Mutex<State>,
}

impl FakeFinance {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn actions(&self) -> Vec<ActionPerformed> {
        self.state().actions.clone()
    }

    pub(crate) fn operation_actions(&self) -> Vec<ActionPerformed> {
        self.actions()
            .into_iter()
            .filter(|a| !a.action.ends_with(".seed"))
            .collect()
    }

    pub(crate) fn events(&self) -> Vec<EventEnvelope> {
        self.state().events.clone()
    }

    pub(crate) fn add_account(&self, account: Account) {
        self.state().accounts.push(account);
    }

    pub(crate) fn add_title(&self, title: Title) {
        self.state().titles.push(title);
    }

    pub(crate) fn add_transaction(&self, transaction: Transaction) {
        self.state().transactions.push(transaction);
    }

    pub(crate) fn add_settlement(&self, settlement: Settlement) {
        self.state().settlements.push(settlement);
    }

    pub(crate) fn add_board_price(&self, board_price: BoardPrice) {
        self.state().board_prices.push(board_price);
    }

    pub(crate) fn add_purchase(&self, purchase: Purchase) {
        self.state().purchases.push(purchase);
    }

    pub(crate) fn add_sale(&self, sale: Sale) {
        self.state().sales.push(sale);
    }

    pub(crate) fn add_withdrawal(&self, withdrawal: Withdrawal) {
        self.state().withdrawals.push(withdrawal);
    }

    pub(crate) fn add_input_purchase(&self, input_purchase: InputPurchase) {
        self.state().input_purchases.push(input_purchase);
    }

    pub(crate) fn set_settings(&self, settings: Settings) {
        self.state()
            .settings
            .insert(settings.company_id(), settings);
    }

    pub(crate) fn title(&self, id: Uuid) -> Option<Title> {
        self.state().titles.iter().find(|t| t.id() == id).cloned()
    }

    pub(crate) fn title_of(
        &self,
        origin: crate::enterprise::value_objects::TitleOrigin,
    ) -> Option<Title> {
        self.state()
            .titles
            .iter()
            .find(|t| t.origin() == origin && t.deleted_at().is_none())
            .cloned()
    }

    pub(crate) fn purchase(&self, id: Uuid) -> Option<Purchase> {
        self.state()
            .purchases
            .iter()
            .find(|p| p.id() == id)
            .cloned()
    }

    pub(crate) fn sale(&self, id: Uuid) -> Option<Sale> {
        self.state().sales.iter().find(|s| s.id() == id).cloned()
    }

    pub(crate) fn withdrawal(&self, id: Uuid) -> Option<Withdrawal> {
        self.state()
            .withdrawals
            .iter()
            .find(|w| w.id() == id)
            .cloned()
    }

    pub(crate) fn input_purchase(&self, id: Uuid) -> Option<InputPurchase> {
        self.state()
            .input_purchases
            .iter()
            .find(|p| p.id() == id)
            .cloned()
    }

    pub(crate) fn transactions(&self) -> Vec<Transaction> {
        self.state().transactions.clone()
    }

    pub(crate) fn settlements(&self) -> Vec<Settlement> {
        self.state().settlements.clone()
    }
}

impl State {
    pub(crate) fn record(&mut self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.push(action.clone());
        self.events.extend(events.iter().cloned());
    }

    pub(crate) fn account_open(&self, company_id: Uuid, id: Uuid) -> Option<chrono::NaiveDate> {
        self.accounts
            .iter()
            .find(|a| a.id() == id && a.company_id() == company_id && a.deleted_at().is_none())
            .map(Account::opening_on)
    }

    pub(crate) fn category_live(&self, company_id: Uuid, id: Uuid) -> bool {
        self.categories
            .iter()
            .any(|c| c.id() == id && c.company_id() == company_id && c.deleted_at().is_none())
    }

    pub(crate) fn check_transaction(&self, transaction: &Transaction) -> Option<Refusal> {
        match self.account_open(transaction.company_id(), transaction.account_id()) {
            None => Some(Refusal::AccountNotFound),
            Some(opening) if transaction.occurred_on() < opening => Some(Refusal::BeforeOpening),
            Some(_) => transaction
                .origin()
                .category_id()
                .filter(|id| !self.category_live(transaction.company_id(), *id))
                .map(|_| Refusal::CategoryNotFound),
        }
    }

    pub(crate) fn check_title(
        &self,
        change: &TitleChange,
    ) -> Result<Option<Refusal>, RepositoryError> {
        self.check_title_after(change, &[])
    }

    pub(crate) fn check_title_after(
        &self,
        change: &TitleChange,
        removed: &[Uuid],
    ) -> Result<Option<Refusal>, RepositoryError> {
        let title = change.title();
        match change {
            TitleChange::Insert(_) => {
                if self.titles.iter().any(|t| {
                    !removed.contains(&t.id())
                        && title.origin().origin_id().is_some()
                        && t.origin() == title.origin()
                        && t.deleted_at().is_none()
                }) {
                    return Err(RepositoryError::Conflict("titles_origin_key".into()));
                }
            }
            TitleChange::Update(_) | TitleChange::Remove(_) => {
                let stored = self.titles.iter().find(|t| t.id() == title.id());
                if stored.is_none_or(|t| t.version() != title.version() || t.deleted_at().is_some())
                {
                    return Err(RepositoryError::Conflict("titles_version".into()));
                }
            }
        }
        if matches!(change, TitleChange::Remove(_)) {
            return Ok(None);
        }
        Ok(
            (!self.category_live(title.company_id(), title.category_id()))
                .then_some(Refusal::CategoryNotFound),
        )
    }

    pub(crate) fn apply_title(&mut self, change: &TitleChange) {
        let title = change.title();
        let stored = Title::restore(
            title.id(),
            title.company_id(),
            title.kind(),
            title.partner_id(),
            title.description(),
            title.category_id(),
            title.origin(),
            title.installments().to_vec(),
            match change {
                TitleChange::Insert(_) => 0,
                _ => title.version() + 1,
            },
            title.created_at(),
            title.deleted_at(),
        )
        .unwrap();
        match self.titles.iter_mut().find(|t| t.id() == title.id()) {
            Some(slot) => *slot = stored,
            None => self.titles.push(stored),
        }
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

pub(crate) fn refused<T>(refusal: Refusal) -> Result<Outcome<T>, RepositoryError> {
    Ok(Outcome::Refused(refusal))
}
