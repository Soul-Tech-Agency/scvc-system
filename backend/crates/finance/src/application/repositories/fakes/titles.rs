use async_trait::async_trait;
use chrono::{Days, NaiveDate};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate, refused};
use crate::application::repositories::{
    DueBuckets, Outcome, Refusal, SettlementFilter, SettlementRepository, TitleChange, TitleFilter,
    TitleRepository, TitleTotals,
};
use crate::enterprise::entities::{Settlement, Title, Transaction};
use crate::enterprise::value_objects::{TitleKind, TitleOrigin, TitleStatusFilter};

pub(crate) fn matches_title(title: &Title, filter: &TitleFilter, today: NaiveDate) -> bool {
    let next = title.next_due_on();
    filter.kind.is_none_or(|k| title.kind() == k)
        && filter.partner_id.is_none_or(|id| title.partner_id() == id)
        && filter
            .category_id
            .is_none_or(|id| title.category_id() == id)
        && filter.origin.is_none_or(|o| title.origin().as_str() == o)
        && filter
            .origin_id
            .is_none_or(|id| title.origin().origin_id() == Some(id))
        && filter
            .ids
            .as_ref()
            .is_none_or(|ids| ids.contains(&title.id()))
        && match filter.status {
            None => true,
            Some(TitleStatusFilter::Open) => next.is_some(),
            Some(TitleStatusFilter::Overdue) => next.is_some_and(|d| d < today),
            Some(TitleStatusFilter::Settled) => next.is_none(),
        }
        && (filter.due_from.is_none() && filter.due_to.is_none()
            || title.installments().iter().any(|i| {
                filter.due_from.is_none_or(|d| i.due_on() >= d)
                    && filter.due_to.is_none_or(|d| i.due_on() <= d)
            }))
}

#[async_trait]
impl TitleRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError> {
        Ok(self
            .title(id)
            .filter(|t| t.company_id() == company_id && t.deleted_at().is_none()))
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Title>, RepositoryError> {
        Ok(self.title(id).filter(|t| t.company_id() == company_id))
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: TitleOrigin,
    ) -> Result<Option<Title>, RepositoryError> {
        Ok(self
            .title_of(origin)
            .filter(|t| t.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<Page<Title>, RepositoryError> {
        let mut items: Vec<Title> = self
            .state()
            .titles
            .iter()
            .filter(|t| t.company_id() == company_id && t.deleted_at().is_none())
            .filter(|t| matches_title(t, filter, today))
            .cloned()
            .collect();
        items.sort_by_key(|t| (t.next_due_on().is_none(), t.next_due_on(), t.id()));
        Ok(paginate(items, page))
    }

    async fn totals(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<TitleTotals, RepositoryError> {
        let limit = today.checked_add_days(Days::new(7)).unwrap_or(today);
        let mut totals = TitleTotals::default();
        let state = self.state();
        let titles = state
            .titles
            .iter()
            .filter(|t| t.company_id() == company_id && t.deleted_at().is_none());
        for title in titles {
            let buckets: &mut DueBuckets = match title.kind() {
                TitleKind::Payable => &mut totals.payable,
                TitleKind::Receivable => &mut totals.receivable,
            };
            for installment in title.installments() {
                if installment.remaining() <= 0 || installment.due_on() > limit {
                    continue;
                }
                let bucket = if installment.due_on() < today {
                    &mut buckets.overdue
                } else if installment.due_on() == today {
                    &mut buckets.due_today
                } else {
                    &mut buckets.next_7_days
                };
                bucket.count += 1;
                bucket.amount += installment.remaining();
            }
        }
        Ok(totals)
    }

    async fn save(
        &self,
        change: &TitleChange,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if let Some(refusal) = state.check_title(change)? {
            return refused(refusal);
        }
        state.apply_title(change);
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state
            .titles
            .iter()
            .all(|t| t.id() != title.id() || t.version() != title.version())
        {
            return Err(RepositoryError::Conflict("titles_version".into()));
        }
        let settlements: Vec<Uuid> = state
            .settlements
            .iter()
            .filter(|s| s.title_id() == title.id())
            .map(Settlement::id)
            .collect();
        state.transactions.retain(|t| {
            !matches!(t.origin(), crate::enterprise::value_objects::TransactionOrigin::Settlement(id) if settlements.contains(&id))
        });
        state.settlements.retain(|s| s.title_id() != title.id());
        state.titles.retain(|t| t.id() != title.id());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }
}

#[async_trait]
impl SettlementRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Settlement>, RepositoryError> {
        Ok(self
            .state()
            .settlements
            .iter()
            .find(|s| s.id() == id && s.company_id() == company_id && s.deleted_at().is_none())
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError> {
        let mut items: Vec<Settlement> = self
            .state()
            .settlements
            .iter()
            .filter(|s| s.company_id() == company_id && s.deleted_at().is_none())
            .filter(|s| filter.title_id.is_none_or(|id| s.title_id() == id))
            .filter(|s| filter.account_id.is_none_or(|id| s.account_id() == id))
            .filter(|s| filter.from.is_none_or(|d| s.settled_on() >= d))
            .filter(|s| filter.to.is_none_or(|d| s.settled_on() <= d))
            .cloned()
            .collect();
        items.sort_by_key(|i| std::cmp::Reverse((i.settled_on(), i.id())));
        Ok(paginate(items, page))
    }

    async fn register(
        &self,
        settlement: &Settlement,
        transaction: &Transaction,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if let Some(refusal) = state.check_transaction(transaction) {
            return refused(refusal);
        }
        let change = TitleChange::Update(title.clone());
        if let Some(refusal) = state.check_title(&change)?
            && refusal != Refusal::CategoryNotFound
        {
            return refused(refusal);
        }
        state.apply_title(&change);
        state.settlements.push(settlement.clone());
        state.transactions.push(transaction.clone());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        settlement: &Settlement,
        transaction: Option<&Transaction>,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        let change = TitleChange::Update(title.clone());
        if let Some(refusal) = state.check_title(&change)?
            && refusal != Refusal::CategoryNotFound
        {
            return refused(refusal);
        }
        state.apply_title(&change);
        if let Some(slot) = state
            .settlements
            .iter_mut()
            .find(|s| s.id() == settlement.id())
        {
            *slot = settlement.clone();
        }
        if let Some(transaction) = transaction
            && let Some(slot) = state
                .transactions
                .iter_mut()
                .find(|t| t.id() == transaction.id())
        {
            *slot = transaction.clone();
        }
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }
}
