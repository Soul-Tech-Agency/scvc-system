use std::cmp::Reverse;
use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::account_repository::{
    AccountCloseView, AccountRepository, AccountTotals, AccountView, RemovedAccountView,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::value_objects::account_kind::AccountKind;

fn view(state: &State, account: &Account) -> AccountView {
    let transactions = state
        .transactions
        .iter()
        .filter(|transaction| transaction.account_id() == account.id());
    AccountView {
        account: account.clone(),
        balance: account.opening_balance()
            + transactions
                .clone()
                .filter(|transaction| !transaction.is_removed())
                .map(|transaction| transaction.signed_amount())
                .sum::<i64>(),
        has_transactions: transactions.count() > 0,
        has_bills: false,
        close: AccountCloseView {
            last_closed_month: state
                .period_closes
                .iter()
                .filter(|close| {
                    close.company_id == account.company_id() && close.account_id == account.id()
                })
                .map(|close| close.month)
                .max(),
            ..AccountCloseView::default_for(account.kind())
        },
    }
}

#[async_trait]
impl AccountRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Account>, RepositoryError> {
        Ok(self
            .find_any(company_id, id)
            .await?
            .filter(|account| !account.is_removed()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Account>, RepositoryError> {
        Ok(self
            .state()
            .accounts
            .iter()
            .find(|account| account.company_id() == company_id && account.id() == id)
            .cloned())
    }

    async fn view(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        let state = self.state();
        Ok(state
            .accounts
            .iter()
            .find(|account| {
                account.company_id() == company_id && account.id() == id && !account.is_removed()
            })
            .map(|account| view(&state, account)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        kind: Option<AccountKind>,
        page: &PageRequest,
    ) -> Result<Page<AccountView>, RepositoryError> {
        let state = self.state();
        let mut accounts: Vec<&Account> = state
            .accounts
            .iter()
            .filter(|account| account.company_id() == company_id && !account.is_removed())
            .filter(|account| kind.is_none_or(|kind| account.kind() == kind))
            .collect();
        accounts.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(paginate(
            accounts
                .into_iter()
                .map(|account| view(&state, account))
                .collect(),
            page,
        ))
    }

    async fn totals(&self, company_id: Uuid) -> Result<AccountTotals, RepositoryError> {
        let state = self.state();
        Ok(AccountTotals {
            balance: state
                .accounts
                .iter()
                .filter(|account| account.company_id() == company_id && !account.is_removed())
                .map(|account| view(&state, account).balance)
                .sum(),
            cards_owed: 0,
        })
    }

    async fn view_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        let state = self.state();
        Ok(state
            .accounts
            .iter()
            .find(|account| {
                account.company_id() == company_id && account.id() == id && account.is_removed()
            })
            .map(|account| view(&state, account)))
    }

    async fn list_removed(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<RemovedAccountView>, RepositoryError> {
        let state = self.state();
        let mut accounts: Vec<&Account> = state
            .accounts
            .iter()
            .filter(|account| account.company_id() == company_id && account.is_removed())
            .collect();
        accounts.sort_by_key(|account| (Reverse(account.deleted_at()), account.id()));
        Ok(paginate(
            accounts
                .into_iter()
                .map(|account| RemovedAccountView {
                    view: view(&state, account),
                    shared: state.account_offers.iter().any(|offer| {
                        offer.account_company_id() == company_id
                            && offer.account_id() == account.id()
                            && !offer.is_withdrawn()
                    }),
                })
                .collect(),
            page,
        ))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        Ok(self
            .state()
            .accounts
            .iter()
            .filter(|account| account.company_id() == company_id && ids.contains(&account.id()))
            .map(|account| (account.id(), account.name().to_string()))
            .collect())
    }

    async fn closed_through(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError> {
        let state = self.state();
        let mut closed: HashMap<Uuid, NaiveDate> = HashMap::new();
        for close in state
            .period_closes
            .iter()
            .filter(|close| close.company_id == company_id && ids.contains(&close.account_id))
        {
            let month = closed.entry(close.account_id).or_insert(close.month);
            *month = (*month).max(close.month);
        }
        Ok(closed)
    }

    async fn ever_removed_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(self
            .state()
            .accounts
            .iter()
            .filter(|account| {
                account.company_id() == company_id
                    && ids.contains(&account.id())
                    && (account.is_removed() || account.restored_at().is_some())
            })
            .map(Account::id)
            .collect())
    }

    async fn live_month_closes(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<Vec<NaiveDate>, RepositoryError> {
        let from = crate::enterprise::value_objects::calendar::first_of_month(from);
        let mut months: Vec<NaiveDate> = self
            .state()
            .month_closes
            .iter()
            .filter(|(company, month)| *company == company_id && *month >= from)
            .map(|(_, month)| *month)
            .collect();
        months.sort();
        months.dedup();
        Ok(months)
    }

    async fn has_transactions(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.state().transactions.iter().any(|transaction| {
            transaction.company_id() == company_id && transaction.account_id() == id
        }))
    }

    async fn first_transaction_on(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<NaiveDate>, RepositoryError> {
        Ok(self
            .state()
            .transactions
            .iter()
            .filter(|transaction| {
                transaction.company_id() == company_id
                    && transaction.account_id() == id
                    && !transaction.is_removed()
            })
            .map(|transaction| transaction.occurred_on())
            .min())
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state.accounts.iter().any(|account| {
            account.company_id() == company_id
                && !account.is_removed()
                && account.name() == name
                && Some(account.id()) != except
        }) || state.cards.iter().any(|card| {
            card.company_id() == company_id
                && !card.is_removed()
                && card.name() == name
                && Some(card.id()) != except
        }))
    }
}
