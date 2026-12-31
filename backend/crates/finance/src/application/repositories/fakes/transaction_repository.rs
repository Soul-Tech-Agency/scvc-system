use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::title_repository::TitleRepository;
use crate::application::repositories::traits::transaction_repository::{
    PeriodBalance, TransactionEntry, TransactionFilter, TransactionRepository,
};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::period::DatePeriod;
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
    let customer_credit = settlement.is_some_and(|settlement| {
        state
            .partner_credits
            .iter()
            .any(|credit| credit.settlement_id == Some(settlement.id()))
    });
    let category_id = match transaction.origin() {
        _ if customer_credit => None,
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
        TransactionOrigin::Transfer(_) | TransactionOrigin::CardBill(_) => state
            .transactions
            .iter()
            .find(|other| other.id() != transaction.id() && other.origin() == transaction.origin())
            .map(Transaction::account_id),
        _ => None,
    };
    TransactionEntry {
        transaction: transaction.clone(),
        balance_after,
        category_id,
        title_id,
        counterpart_account_id,
        customer_credit,
        payroll_hidden: false,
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
        let hidden = if filter.hide_pay {
            let ids: Vec<Uuid> = self
                .state()
                .transactions
                .iter()
                .map(Transaction::id)
                .collect();
            self.payroll_among(company_id, &ids).await?
        } else {
            HashSet::new()
        };
        let state = self.state();
        let mut entries: Vec<TransactionEntry> = state
            .transactions
            .iter()
            .filter(|transaction| {
                transaction.company_id() == company_id
                    && (!transaction.is_removed()
                        || filter.reversed
                            && matches!(
                                transaction.origin(),
                                TransactionOrigin::Manual(_) | TransactionOrigin::Transfer(_)
                            ))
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
            .map(|transaction| TransactionEntry {
                payroll_hidden: hidden.contains(&transaction.id()),
                ..entry(&state, transaction)
            })
            .filter(|entry| {
                filter
                    .category_id
                    .is_none_or(|id| entry.category_id == Some(id))
                    && (!entry.payroll_hidden
                        || filter.category_id.is_none() && filter.planting_id.is_none())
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

    async fn period_balances(
        &self,
        company_id: Uuid,
        account_id: Option<Uuid>,
        period: &DatePeriod,
    ) -> Result<Vec<PeriodBalance>, RepositoryError> {
        let state = self.state();
        let mut balances: Vec<PeriodBalance> = state
            .accounts
            .iter()
            .filter(|account| {
                account.company_id() == company_id
                    && !account.is_removed()
                    && account_id.is_none_or(|id| account.id() == id)
            })
            .map(|account| {
                let moved = |until: &dyn Fn(&Transaction) -> bool| {
                    state
                        .transactions
                        .iter()
                        .filter(|transaction| {
                            transaction.account_id() == account.id()
                                && !transaction.is_removed()
                                && until(transaction)
                        })
                        .map(Transaction::signed_amount)
                        .sum::<i64>()
                };
                PeriodBalance {
                    account_id: account.id(),
                    account_name: account.name().to_string(),
                    opening: account.opening_balance()
                        + moved(&|transaction| {
                            period
                                .from()
                                .is_some_and(|from| transaction.occurred_on() < from)
                        }),
                    closing: account.opening_balance()
                        + moved(&|transaction| {
                            period.to().is_none_or(|to| transaction.occurred_on() <= to)
                        }),
                }
            })
            .collect();
        balances
            .sort_by(|a, b| (&a.account_name, a.account_id).cmp(&(&b.account_name, b.account_id)));
        Ok(balances)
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
