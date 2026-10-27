use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::transaction_repository::{
    TransactionEntry, TransactionFilter, TransactionRepository,
};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

fn entry(state: &State, transaction: &Transaction) -> TransactionEntry {
    let opening = state
        .accounts
        .iter()
        .find(|account| account.id() == transaction.account_id())
        .map_or(0, |account| account.opening_balance());
    let key = |t: &Transaction| (t.occurred_on(), t.created_at(), t.id());
    let balance_after = opening
        + state
            .transactions
            .iter()
            .filter(|other| {
                other.account_id() == transaction.account_id()
                    && !other.is_removed()
                    && key(other) <= key(transaction)
            })
            .map(Transaction::signed_amount)
            .sum::<i64>();
    let settlement = match transaction.origin() {
        TransactionOrigin::Settlement(id) => state
            .settlements
            .iter()
            .find(|settlement| settlement.id() == id),
        _ => None,
    };
    let title_id = settlement.map(|settlement| settlement.title_id());
    let category_id = match transaction.origin() {
        TransactionOrigin::Manual(category_id) => Some(category_id),
        _ => title_id.and_then(|title_id| {
            state
                .titles
                .iter()
                .find(|title| title.id() == title_id)
                .map(|title| title.category_id())
        }),
    };
    let counterpart_account_id = match transaction.origin() {
        TransactionOrigin::Transfer(transfer_id) => state
            .transactions
            .iter()
            .find(|other| {
                other.id() != transaction.id()
                    && other.origin() == TransactionOrigin::Transfer(transfer_id)
            })
            .map(Transaction::account_id),
        _ => None,
    };
    TransactionEntry {
        transaction: transaction.clone(),
        balance_after,
        category_id,
        title_id,
        counterpart_account_id,
    }
}

#[async_trait]
impl TransactionRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError> {
        Ok(self
            .state()
            .transactions
            .iter()
            .find(|transaction| {
                transaction.company_id() == company_id
                    && transaction.id() == id
                    && !transaction.is_removed()
            })
            .cloned())
    }

    async fn entry(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TransactionEntry>, RepositoryError> {
        let state = self.state();
        Ok(state
            .transactions
            .iter()
            .find(|transaction| {
                transaction.company_id() == company_id
                    && transaction.id() == id
                    && !transaction.is_removed()
            })
            .map(|transaction| entry(&state, transaction)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TransactionFilter,
        page: &PageRequest,
    ) -> Result<Page<TransactionEntry>, RepositoryError> {
        let state = self.state();
        let mut entries: Vec<TransactionEntry> = state
            .transactions
            .iter()
            .filter(|transaction| {
                transaction.company_id() == company_id && !transaction.is_removed()
            })
            .filter(|transaction| {
                filter
                    .account_id
                    .is_none_or(|id| transaction.account_id() == id)
                    && filter.period.contains(transaction.occurred_on())
                    && filter
                        .direction
                        .is_none_or(|direction| transaction.direction() == direction)
                    && filter
                        .planting_id
                        .is_none_or(|id| transaction.planting_id() == Some(id))
            })
            .map(|transaction| entry(&state, transaction))
            .filter(|entry| {
                filter
                    .category_id
                    .is_none_or(|id| entry.category_id == Some(id))
            })
            .collect();
        entries.sort_by_key(|entry| {
            std::cmp::Reverse((
                entry.transaction.occurred_on(),
                entry.transaction.created_at(),
                entry.transaction.id(),
            ))
        });
        Ok(paginate(entries, page))
    }

    async fn of_transfer(
        &self,
        company_id: Uuid,
        transfer_id: Uuid,
    ) -> Result<Vec<Transaction>, RepositoryError> {
        Ok(self
            .state()
            .transactions
            .iter()
            .filter(|transaction| {
                transaction.company_id() == company_id
                    && !transaction.is_removed()
                    && transaction.origin() == TransactionOrigin::Transfer(transfer_id)
            })
            .cloned()
            .collect())
    }

    async fn of_settlement(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError> {
        Ok(self
            .state()
            .transactions
            .iter()
            .find(|transaction| {
                transaction.company_id() == company_id
                    && !transaction.is_removed()
                    && transaction.origin() == TransactionOrigin::Settlement(settlement_id)
            })
            .cloned())
    }
}
