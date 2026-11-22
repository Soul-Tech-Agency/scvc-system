use async_trait::async_trait;
use shared_kernel::RepositoryError;

use super::{FakeFinance, State, refused};
use crate::application::repositories::{Changes, OperationWriter, Outcome, Refusal, Write};
use crate::enterprise::value_objects::CommercialStatus;

fn upsert<T: Clone, S: PartialEq>(
    items: &mut Vec<T>,
    write: &Write<T, S>,
    id: impl Fn(&T) -> uuid::Uuid,
    status: impl Fn(&T) -> S,
) -> Result<(), RepositoryError> {
    match write {
        Write::Insert(entity) => {
            if items.iter().any(|i| id(i) == id(entity)) {
                return Err(RepositoryError::Conflict("duplicate".into()));
            }
            items.push(entity.clone());
        }
        Write::Update(entity, expected) => {
            let slot = items
                .iter_mut()
                .find(|i| id(i) == id(entity) && status(i) == *expected)
                .ok_or_else(|| RepositoryError::Conflict("status".into()))?;
            *slot = entity.clone();
        }
    }
    Ok(())
}

fn upsert_versioned<T: Clone, S: PartialEq>(
    items: &mut Vec<T>,
    write: &Write<T, S>,
    id: impl Fn(&T) -> uuid::Uuid,
    status: impl Fn(&T) -> S,
    version: impl Fn(&T) -> i64,
    stored: impl Fn(&T) -> T,
) -> Result<(), RepositoryError> {
    match write {
        Write::Insert(_) => upsert(items, write, id, status),
        Write::Update(entity, expected) => {
            let slot = items
                .iter_mut()
                .find(|i| {
                    id(i) == id(entity) && status(i) == *expected && version(i) == version(entity)
                })
                .ok_or_else(|| RepositoryError::Conflict("version".into()))?;
            *slot = stored(entity);
            Ok(())
        }
    }
}

impl State {
    fn check(&self, changes: &Changes) -> Result<Option<Refusal>, RepositoryError> {
        for write in &changes.purchases {
            let fresh = match write {
                Write::Insert(_) => true,
                Write::Update(_, status) => *status == CommercialStatus::Pending,
            };
            if let Some(spot) = write.entity().spot_price().filter(|_| fresh)
                && !self
                    .board_prices
                    .iter()
                    .any(|b| b.id() == spot.board_price_id())
            {
                return Ok(Some(Refusal::BoardPriceNotFound));
            }
        }
        for write in &changes.input_purchases {
            if let Write::Insert(purchase) = write
                && !self.category_live(purchase.company_id(), purchase.category_id())
            {
                return Ok(Some(Refusal::CategoryNotFound));
            }
        }
        for (_, transaction) in &changes.settlements {
            if let Some(refusal) = self.check_transaction(transaction) {
                return Ok(Some(refusal));
            }
        }
        let removed: Vec<uuid::Uuid> = changes
            .titles
            .iter()
            .filter(|c| matches!(c, crate::application::repositories::TitleChange::Remove(_)))
            .map(|c| c.title().id())
            .collect();
        for change in &changes.titles {
            if let Some(refusal) = self.check_title_after(change, &removed)? {
                return Ok(Some(refusal));
            }
        }
        Ok(None)
    }
}

#[async_trait]
impl OperationWriter for FakeFinance {
    async fn commit(&self, changes: Changes) -> Result<Outcome<bool>, RepositoryError> {
        if let Some(error) = changes.refusal() {
            return Err(error);
        }
        let mut state = self.state();
        if let Some(inbox) = &changes.inbox
            && state.inbox.contains(&(inbox.event_id, inbox.subscriber))
        {
            return Ok(Outcome::Done(false));
        }
        if let Some(read) = &changes.settings_read
            && state
                .settings
                .get(&read.company_id())
                .is_none_or(|current| current != read)
        {
            return Err(RepositoryError::Conflict("settings".into()));
        }
        if let Some(refusal) = state.check(&changes)? {
            return refused(refusal);
        }
        if let Some(board_price) = &changes.board_price
            && state.board_prices.iter().any(|b| {
                b.company_id() == board_price.company_id()
                    && b.product_id() == board_price.product_id()
                    && b.effective_at() == board_price.effective_at()
            })
        {
            return Err(RepositoryError::Conflict(
                "board_prices_effective_key".into(),
            ));
        }
        let mut next = State {
            purchases: state.purchases.clone(),
            sales: state.sales.clone(),
            withdrawals: state.withdrawals.clone(),
            input_purchases: state.input_purchases.clone(),
            freights: state.freights.clone(),
            ..State::default()
        };
        for write in &changes.purchases {
            upsert_versioned(
                &mut next.purchases,
                write,
                |p| p.id(),
                |p| p.status(),
                |p| p.version(),
                |p| p.stored(),
            )?;
        }
        for write in &changes.sales {
            upsert_versioned(
                &mut next.sales,
                write,
                |s| s.id(),
                |s| s.status(),
                |s| s.version(),
                |s| s.stored(),
            )?;
        }
        for write in &changes.withdrawals {
            upsert_versioned(
                &mut next.withdrawals,
                write,
                |w| w.id(),
                |w| w.status(),
                |w| w.version(),
                |w| w.stored(),
            )?;
        }
        for write in &changes.input_purchases {
            upsert(&mut next.input_purchases, write, |p| p.id(), |p| p.status())?;
        }
        for write in &changes.freights {
            upsert_versioned(
                &mut next.freights,
                write,
                |f| f.id(),
                |_| (),
                |f| f.version(),
                |f| f.stored(),
            )?;
        }
        state.purchases = next.purchases;
        state.sales = next.sales;
        state.withdrawals = next.withdrawals;
        state.input_purchases = next.input_purchases;
        state.freights = next.freights;
        for change in &changes.titles {
            state.apply_title(change);
        }
        for (settlement, transaction) in &changes.settlements {
            state.settlements.push(settlement.clone());
            state.transactions.push(transaction.clone());
        }
        if let Some(settings) = changes.settings {
            state.settings.insert(settings.company_id(), settings);
        }
        if let Some(board_price) = changes.board_price {
            state.board_prices.push(board_price);
        }
        if let Some(inbox) = changes.inbox {
            state.inbox.insert((inbox.event_id, inbox.subscriber));
        }
        state.actions.extend(changes.actions);
        state.events.extend(changes.events);
        Ok(Outcome::Done(true))
    }
}

pub(crate) struct SettingsChangedBeforeCommit {
    pub(crate) fake: std::sync::Arc<FakeFinance>,
    pub(crate) company_id: uuid::Uuid,
    pub(crate) seen: std::sync::Mutex<Option<bool>>,
}

impl SettingsChangedBeforeCommit {
    pub(crate) fn new(fake: std::sync::Arc<FakeFinance>, company_id: uuid::Uuid) -> Self {
        Self {
            fake,
            company_id,
            seen: std::sync::Mutex::new(None),
        }
    }

    pub(crate) fn carried_settings(&self) -> Option<bool> {
        *self.seen.lock().unwrap()
    }
}

#[async_trait]
impl OperationWriter for SettingsChangedBeforeCommit {
    async fn commit(&self, changes: Changes) -> Result<Outcome<bool>, RepositoryError> {
        *self.seen.lock().unwrap() = Some(changes.settings_read.is_some());
        let current = self
            .fake
            .state()
            .settings
            .get(&self.company_id)
            .cloned()
            .unwrap_or_else(|| crate::enterprise::entities::Settings::default_for(self.company_id));
        let changed = crate::enterprise::entities::Settings::restore(
            self.company_id,
            current.withdrawal_markup_per_sack() + 1,
            current.drying_cleaning_fee_per_sack(),
        )
        .unwrap();
        self.fake.set_settings(changed);
        self.fake.commit(changes).await
    }
}
