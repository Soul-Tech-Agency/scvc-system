use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::AccessKey;
use uuid::Uuid;

use super::{FakeFinance, State};
use crate::application::ports::fiscal_note_reader::{NoteOperationKind, NotePurchase};
use crate::application::queries::fiscal_note::{MatchQuery, MatchVisibility, OperationMatch};
use crate::application::repositories::traits::fiscal_note_title_repository::{
    FiscalNoteTitleLock, FiscalNoteTitleRepository, TitleFromNote,
};
use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
use crate::application::usecases::period_lock::refusal_of;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodTouch};
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// Titles made from notes over the fake store; `create` answers `Existing` as the unique index
/// would. `held` is true while a lock is taken and not yet used or dropped. `registered` is
/// what `matching` looks into.
pub struct FakeFiscalNoteTitles {
    pub store: Arc<FakeFinance>,
    pub held: Arc<AtomicBool>,
    pub registered: Arc<Mutex<Vec<FakeRegistered>>>,
}

pub struct FakeRegistered {
    pub partner_id: Uuid,
    pub total: i64,
    pub payroll: bool,
    pub found: OperationMatch,
}

impl FakeFiscalNoteTitles {
    pub fn new(store: Arc<FakeFinance>) -> Self {
        Self {
            store,
            held: Arc::new(AtomicBool::new(false)),
            registered: Arc::default(),
        }
    }
}

fn live(store: &FakeFinance, company_id: Uuid, invoice_id: Uuid) -> Option<Title> {
    store.live_titles().into_iter().find(|title| {
        title.company_id() == company_id && title.fiscal_invoice_id() == Some(invoice_id)
    })
}

fn has_bill(state: &State, origin: TitleOrigin) -> bool {
    state
        .titles
        .iter()
        .any(|title| title.origin() == origin && !title.is_removed() && !title.is_reversed())
}

/// Each purchase of the company, the note it was opened from, and whether it still uses its note.
fn purchases(state: &State, company_id: Uuid) -> Vec<(NotePurchase, Option<Uuid>, bool)> {
    let grain = state
        .purchases
        .iter()
        .filter(|purchase| purchase.company_id() == company_id)
        .map(|purchase| {
            let uses = match purchase.status() {
                CommercialStatus::Canceled => false,
                CommercialStatus::Reverted => has_bill(state, TitleOrigin::Purchase(purchase.id())),
                _ => true,
            };
            let note = purchase.fiscal_note().map(|note| note.invoice_id);
            ((NoteOperationKind::Purchase, purchase.id()), note, uses)
        });
    let supplies = state
        .input_purchases
        .iter()
        .filter(|purchase| purchase.company_id() == company_id)
        .map(|purchase| {
            let uses = match purchase.status() {
                InputPurchaseStatus::Registered => true,
                InputPurchaseStatus::Canceled => false,
                InputPurchaseStatus::Reverted => {
                    has_bill(state, TitleOrigin::InputPurchase(purchase.id()))
                }
            };
            let note = purchase.fiscal_note().map(|note| note.invoice_id);
            (
                (NoteOperationKind::InputPurchase, purchase.id()),
                note,
                uses,
            )
        });
    grain.chain(supplies).collect()
}

fn using(
    store: &FakeFinance,
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<NotePurchase>,
) -> Option<NotePurchase> {
    let purchases = purchases(&store.state(), company_id);
    purchases
        .iter()
        .find(|(_, note, uses)| *uses && *note == Some(invoice_id))
        .map(|(purchase, _, _)| *purchase)
        .or_else(|| {
            linked.filter(|linked| {
                !purchases
                    .iter()
                    .any(|(purchase, _, uses)| purchase == linked && !uses)
            })
        })
}

#[async_trait]
impl FiscalNoteTitleRepository for FakeFiscalNoteTitles {
    async fn by_fiscal_invoice(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<Title>, RepositoryError> {
        Ok(live(&self.store, company_id, invoice_id))
    }

    async fn matching(
        &self,
        _company_id: Uuid,
        queries: &[MatchQuery],
        visibility: MatchVisibility,
    ) -> Result<Vec<OperationMatch>, RepositoryError> {
        let registered = self.registered.lock().unwrap();
        Ok(queries
            .iter()
            .enumerate()
            .flat_map(|(query, asked)| {
                registered
                    .iter()
                    .filter(move |known| {
                        (known.partner_id, known.total) == (asked.partner_id, asked.total)
                            && (visibility.payroll || !known.payroll)
                    })
                    .map(move |known| OperationMatch {
                        query,
                        ..known.found.clone()
                    })
            })
            .collect())
    }

    async fn purchase_using(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<NotePurchase>,
    ) -> Result<Option<NotePurchase>, RepositoryError> {
        Ok(using(&self.store, company_id, invoice_id, linked))
    }

    async fn lock(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        _periods: &[PeriodTouch],
    ) -> Result<Box<dyn FiscalNoteTitleLock>, RepositoryError> {
        self.held.store(true, Ordering::SeqCst);
        Ok(Box::new(FakeLock {
            store: self.store.clone(),
            company_id,
            invoice_id,
            held: self.held.clone(),
        }))
    }
}

struct FakeLock {
    store: Arc<FakeFinance>,
    company_id: Uuid,
    invoice_id: Uuid,
    held: Arc<AtomicBool>,
}

impl Drop for FakeLock {
    fn drop(&mut self) {
        self.held.store(false, Ordering::SeqCst);
    }
}

#[async_trait]
impl FiscalNoteTitleLock for FakeLock {
    async fn live_title(&mut self) -> Result<Option<Uuid>, RepositoryError> {
        Ok(live(&self.store, self.company_id, self.invoice_id).map(|title| title.id()))
    }

    async fn hold_sales(&mut self, _keys: &[AccessKey]) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn purchase_using(
        &mut self,
        invoice_id: Uuid,
        linked: Option<NotePurchase>,
    ) -> Result<Option<NotePurchase>, RepositoryError> {
        Ok(using(&self.store, self.company_id, invoice_id, linked))
    }

    async fn create(
        self: Box<Self>,
        title: &Title,
        periods: &[PeriodTouch],
        action: &ActionPerformed,
    ) -> Result<TitleFromNote, RepositoryError> {
        if let Some(existing) = live(&self.store, self.company_id, self.invoice_id) {
            return Ok(TitleFromNote::Existing(existing.id()));
        }
        let mut state = self.store.state();
        if let Some(touch) = periods.iter().find(|touch| {
            state
                .month_closes
                .contains(&(touch.company_id, touch.month))
        }) {
            return Err(refusal_of(
                ClosedPeriod::Month { month: touch.month },
                None,
                false,
            ));
        }
        state.titles.push(title.clone());
        state.actions.push(action.clone());
        state.commits += 1;
        Ok(TitleFromNote::Created)
    }

    async fn commit(self: Box<Self>, changes: Changes) -> Result<bool, RepositoryError> {
        self.store.commit(changes).await
    }
}
