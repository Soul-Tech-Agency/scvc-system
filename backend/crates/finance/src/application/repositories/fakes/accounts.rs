use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate, refused};
use crate::application::repositories::{
    AccountRepository, AccountView, CategoryFilter, CategoryRepository, CategoryTotals, Outcome,
    Refusal, SeedAction, SettingsRepository, TransactionFilter, TransactionRepository,
};
use crate::enterprise::entities::{Account, Category, Settings, Transaction};
use crate::enterprise::value_objects::{SystemCategory, TransactionOrigin};

impl State {
    fn read_transaction(&self, transaction: &Transaction) -> Transaction {
        let category_id = match transaction.origin() {
            TransactionOrigin::Settlement(id) => self
                .settlements
                .iter()
                .find(|s| s.id() == id)
                .and_then(|s| self.titles.iter().find(|t| t.id() == s.title_id()))
                .map(|t| t.category_id()),
            _ => None,
        };
        transaction.clone().with_title_category(category_id)
    }

    fn view(&self, account: &Account) -> AccountView {
        let moved: i64 = self
            .transactions
            .iter()
            .filter(|t| t.account_id() == account.id() && t.deleted_at().is_none())
            .map(Transaction::signed_amount)
            .sum();
        AccountView {
            account: account.clone(),
            balance: account.opening_balance() + moved,
            has_transactions: self
                .transactions
                .iter()
                .any(|t| t.account_id() == account.id()),
        }
    }

    fn account_name_taken(&self, account: &Account) -> bool {
        self.accounts.iter().any(|a| {
            a.company_id() == account.company_id()
                && a.id() != account.id()
                && a.deleted_at().is_none()
                && a.name() == account.name()
        })
    }

    fn store_account(&mut self, account: &Account, action: &ActionPerformed) {
        match self.accounts.iter_mut().find(|a| a.id() == account.id()) {
            Some(slot) => *slot = account.clone(),
            None => self.accounts.push(account.clone()),
        }
        self.record(action, &[]);
    }

    fn category_name_taken(&self, category: &Category) -> bool {
        self.categories.iter().any(|c| {
            c.company_id() == category.company_id()
                && c.id() != category.id()
                && c.deleted_at().is_none()
                && c.name() == category.name()
        })
    }
}

#[async_trait]
impl AccountRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        let state = self.state();
        Ok(state
            .accounts
            .iter()
            .find(|a| a.id() == id && a.company_id() == company_id && a.deleted_at().is_none())
            .map(|a| state.view(a)))
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        let state = self.state();
        Ok(state
            .accounts
            .iter()
            .find(|a| a.id() == id && a.company_id() == company_id)
            .map(|a| state.view(a)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<AccountView>, RepositoryError> {
        let state = self.state();
        let mut accounts: Vec<AccountView> = state
            .accounts
            .iter()
            .filter(|a| a.company_id() == company_id && a.deleted_at().is_none())
            .map(|a| state.view(a))
            .collect();
        accounts.sort_by(|a, b| {
            (a.account.name(), a.account.id()).cmp(&(b.account.name(), b.account.id()))
        });
        Ok(paginate(accounts, page))
    }

    async fn register(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.account_name_taken(account) {
            return refused(Refusal::AccountNameInUse);
        }
        state.store_account(account, action);
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        account: &Account,
        opening_changed: bool,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if opening_changed
            && state
                .transactions
                .iter()
                .any(|t| t.account_id() == account.id())
        {
            return refused(Refusal::AccountLockedByTransactions);
        }
        if state.account_name_taken(account) {
            return refused(Refusal::AccountNameInUse);
        }
        state.store_account(account, action);
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        let Some(stored) = state.accounts.iter().find(|a| a.id() == account.id()) else {
            return refused(Refusal::AccountNotFound);
        };
        if state.view(stored).balance != 0 {
            return refused(Refusal::AccountHasBalance);
        }
        state.store_account(account, action);
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state
            .transactions
            .iter()
            .any(|t| t.account_id() == account.id())
        {
            return refused(Refusal::AccountHasTransactions);
        }
        state.accounts.retain(|a| a.id() != account.id());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }
}

#[async_trait]
impl TransactionRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError> {
        let state = self.state();
        Ok(state
            .transactions
            .iter()
            .find(|t| t.id() == id && t.company_id() == company_id && t.deleted_at().is_none())
            .map(|t| state.read_transaction(t)))
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: TransactionOrigin,
    ) -> Result<Vec<Transaction>, RepositoryError> {
        Ok(self
            .state()
            .transactions
            .iter()
            .filter(|t| {
                t.company_id() == company_id && t.origin() == origin && t.deleted_at().is_none()
            })
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TransactionFilter,
        page: &PageRequest,
    ) -> Result<Page<Transaction>, RepositoryError> {
        let state = self.state();
        let mut items: Vec<Transaction> = state
            .transactions
            .iter()
            .filter(|t| t.company_id() == company_id && t.deleted_at().is_none())
            .map(|t| state.read_transaction(t))
            .filter(|t| filter.account_id.is_none_or(|id| t.account_id() == id))
            .filter(|t| filter.from.is_none_or(|d| t.occurred_on() >= d))
            .filter(|t| filter.to.is_none_or(|d| t.occurred_on() <= d))
            .filter(|t| filter.direction.is_none_or(|d| t.direction() == d))
            .filter(|t| {
                filter
                    .category_id
                    .is_none_or(|id| t.category_id() == Some(id))
            })
            .collect();
        items.sort_by(|a, b| {
            (b.occurred_on(), b.created_at(), b.id()).cmp(&(
                a.occurred_on(),
                a.created_at(),
                a.id(),
            ))
        });
        Ok(paginate(items, page))
    }

    async fn register(
        &self,
        transactions: &[Transaction],
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if let Some(refusal) = transactions.iter().find_map(|t| state.check_transaction(t)) {
            return refused(refusal);
        }
        state.transactions.extend(transactions.iter().cloned());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        transactions: &[Transaction],
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        for transaction in transactions {
            let slot = state
                .transactions
                .iter_mut()
                .find(|t| t.id() == transaction.id() && t.deleted_at().is_none())
                .ok_or_else(|| RepositoryError::Conflict("transactions_removed".into()))?;
            *slot = transaction.clone();
        }
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }
}

#[async_trait]
impl CategoryRepository for FakeFinance {
    async fn ensure_defaults(
        &self,
        company_id: Uuid,
        defaults: &[Category],
        action: SeedAction,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        let existing: Vec<SystemCategory> = state
            .categories
            .iter()
            .filter(|c| c.company_id() == company_id)
            .filter_map(Category::system_key)
            .collect();
        let first = existing.is_empty();
        let mut inserted = Vec::new();
        for category in defaults {
            let wanted = match category.system_key() {
                Some(key) => !existing.contains(&key),
                None => first && !state.category_name_taken(category),
            };
            if wanted {
                state.categories.push(category.clone());
                inserted.push(category.clone());
            }
        }
        if !inserted.is_empty() {
            let action = action(&inserted);
            state.record(&action, &[]);
        }
        Ok(())
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Category>, RepositoryError> {
        Ok(self
            .state()
            .categories
            .iter()
            .find(|c| c.id() == id && c.company_id() == company_id && c.deleted_at().is_none())
            .cloned())
    }

    async fn find_system(
        &self,
        company_id: Uuid,
        key: SystemCategory,
    ) -> Result<Option<Category>, RepositoryError> {
        Ok(self
            .state()
            .categories
            .iter()
            .find(|c| c.company_id() == company_id && c.system_key() == Some(key))
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CategoryFilter,
        page: &PageRequest,
    ) -> Result<Page<Category>, RepositoryError> {
        let mut items: Vec<Category> = self
            .state()
            .categories
            .iter()
            .filter(|c| c.company_id() == company_id && c.deleted_at().is_none())
            .filter(|c| filter.kind.is_none_or(|k| c.kind() == k))
            .cloned()
            .collect();
        items.sort_by(|a, b| {
            (a.kind().as_str(), a.name(), a.id()).cmp(&(b.kind().as_str(), b.name(), b.id()))
        });
        Ok(paginate(items, page))
    }

    async fn register(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.category_name_taken(category) {
            return refused(Refusal::CategoryNameInUse);
        }
        state.categories.push(category.clone());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.category_name_taken(category) {
            return refused(Refusal::CategoryNameInUse);
        }
        let Some(slot) = state
            .categories
            .iter_mut()
            .find(|c| c.id() == category.id() && c.deleted_at().is_none())
        else {
            return refused(Refusal::CategoryNotFound);
        };
        *slot = category.clone();
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        let in_use = state
            .titles
            .iter()
            .any(|t| t.category_id() == category.id() && t.deleted_at().is_none())
            || state.transactions.iter().any(|t| {
                t.origin().category_id() == Some(category.id()) && t.deleted_at().is_none()
            });
        if in_use {
            return refused(Refusal::CategoryInUse);
        }
        if let Some(slot) = state
            .categories
            .iter_mut()
            .find(|c| c.id() == category.id())
        {
            *slot = category.clone();
        }
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError> {
        let state = self.state();
        let in_period = |date: NaiveDate| date >= from && date <= to;
        let mut categories: Vec<Category> = state
            .categories
            .iter()
            .filter(|c| c.company_id() == company_id && c.deleted_at().is_none())
            .cloned()
            .collect();
        categories.sort_by(|a, b| {
            (a.kind().as_str(), a.name(), a.id()).cmp(&(b.kind().as_str(), b.name(), b.id()))
        });
        Ok(categories
            .into_iter()
            .map(|category| {
                let titles: Vec<_> = state
                    .titles
                    .iter()
                    .filter(|t| t.category_id() == category.id() && t.deleted_at().is_none())
                    .collect();
                let due = titles
                    .iter()
                    .flat_map(|t| t.installments())
                    .filter(|i| in_period(i.due_on()))
                    .map(|i| i.amount())
                    .sum();
                let settled: i64 = state
                    .settlements
                    .iter()
                    .filter(|s| s.deleted_at().is_none() && in_period(s.settled_on()))
                    .filter(|s| titles.iter().any(|t| t.id() == s.title_id()))
                    .map(|s| s.total())
                    .sum();
                let manual: i64 = state
                    .transactions
                    .iter()
                    .filter(|t| t.deleted_at().is_none() && in_period(t.occurred_on()))
                    .filter(|t| t.origin().category_id() == Some(category.id()))
                    .map(Transaction::amount)
                    .sum();
                CategoryTotals {
                    category,
                    due,
                    done: settled + manual,
                }
            })
            .collect())
    }
}

#[async_trait]
impl SettingsRepository for FakeFinance {
    async fn get(
        &self,
        company_id: Uuid,
        seed: &ActionPerformed,
    ) -> Result<Settings, RepositoryError> {
        let mut state = self.state();
        if let Some(settings) = state.settings.get(&company_id) {
            return Ok(settings.clone());
        }
        let settings = Settings::default_for(company_id);
        state.settings.insert(company_id, settings.clone());
        state.record(seed, &[]);
        Ok(settings)
    }
}
