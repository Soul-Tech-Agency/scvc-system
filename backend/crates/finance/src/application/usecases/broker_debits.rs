//! What a broker was proposed to give back, as the acts on his bill lower it (ADR 0037 R2 12.3).
use std::cmp::Reverse;
use std::collections::HashSet;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::Repositories;
use super::brokerage::take_off;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::broker_debit::{BrokerDebit, BrokerDebitEvent};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::broker_debit::BrokerDebitCause;
use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone)]
struct Debit {
    state: BrokerDebit,
    amount_before: i64,
    /// The bill of a debit somebody confirmed.
    bill: Option<Title>,
    /// The bill as the rest of the commit left it.
    bill_before: Option<Title>,
    /// The bill came out of the commit, and goes back to it.
    taken: bool,
    events: Vec<BrokerDebitEvent>,
}

/// The debits proposed to the broker of a brokerage.
#[derive(Debug, Clone, Default)]
pub struct Debits(Vec<Debit>);

impl Debits {
    pub async fn load(
        repositories: &Repositories,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Self, UseCaseError> {
        let debits = repositories
            .commissions
            .broker_debits(company_id, brokerage_id)
            .await?;
        let origins: Vec<TitleOrigin> = debits
            .iter()
            .map(|debit| TitleOrigin::BrokerDebit(debit.proposal_id))
            .collect();
        let bills = repositories.titles.by_origins(company_id, &origins).await?;
        Ok(Self(
            debits
                .into_iter()
                .zip(origins)
                .map(|(state, origin)| {
                    let bill = bills.iter().find(|bill| bill.origin() == origin).cloned();
                    Debit {
                        amount_before: state.amount,
                        state,
                        bill_before: bill.clone(),
                        bill,
                        taken: false,
                        events: Vec::new(),
                    }
                })
                .collect(),
        ))
    }

    pub fn find(&self, proposal_id: Uuid) -> Option<&BrokerDebit> {
        self.0
            .iter()
            .map(|debit| &debit.state)
            .find(|state| state.proposal_id == proposal_id)
    }

    /// What they add up to.
    pub fn worth(&self) -> i64 {
        self.0.iter().map(|debit| debit.state.amount).sum()
    }

    /// The debits and their bills as this commit already changed them: each bill is written once.
    pub fn take_changed(&mut self, changes: &mut Changes) {
        for debit in &mut self.0 {
            for event in &changes.broker_debit_events {
                if event.proposal_id == debit.state.proposal_id {
                    debit.state.follow(event);
                    debit.amount_before = event.amount;
                }
            }
            let index = debit.bill.as_ref().and_then(|bill| {
                changes
                    .titles
                    .iter()
                    .position(|stored| stored.entity().id() == bill.id())
            });
            if let Some(index) = index {
                let bill = changes.titles.remove(index).entity().clone();
                debit.bill_before = Some(bill.clone());
                debit.bill = Some(bill);
                debit.taken = true;
            }
        }
    }

    /// Whether `changes` leaves nothing settled on the bill of a debit that waits to be checked.
    pub fn is_freed_by(&self, changes: &Changes) -> bool {
        self.0.iter().any(|debit| {
            debit.state.to_check
                && debit.bill.as_ref().is_some_and(|bill| {
                    changes
                        .titles
                        .iter()
                        .map(Stored::entity)
                        .any(|title| title.id() == bill.id() && !title.has_settlements())
                })
        })
    }

    /// Takes off them what they add up to above `kept`, the most the broker still holds of loads
    /// undone: first the debit of a load `marked`, then the newest with nothing settled on its bill,
    /// and a refused one last. The bill of one that waited to be checked follows it as soon as
    /// nothing is settled there.
    pub fn level(
        &mut self,
        kept: i64,
        cause: BrokerDebitCause,
        marked: &HashSet<Uuid>,
    ) -> Result<(), DomainError> {
        let mut above = self.worth() - kept;
        self.0.sort_by_key(|debit| {
            (
                debit.state.declined,
                !marked.contains(&debit.state.commission_id),
                debit.is_settled(),
                Reverse((debit.state.created_at, debit.state.proposal_id)),
            )
        });
        for debit in &mut self.0 {
            let less = above.clamp(0, debit.state.amount);
            above -= less;
            debit.lower(less, cause)?;
        }
        Ok(())
    }

    /// The months the bills of the debits of these commissions are due in.
    pub fn due_months_of(&self, commissions: &HashSet<Uuid>) -> Vec<NaiveDate> {
        self.0
            .iter()
            .filter(|debit| commissions.contains(&debit.state.commission_id))
            .flat_map(Debit::due_months)
            .collect()
    }

    /// The load these commissions were of came back worth `value`: what the broker still holds of it
    /// pays it, and comes off its debits. Answers how much. A debit he already gave something back
    /// of, or whose bill is due in a `closed` month, stays whole for a person to check, and a refused
    /// one stays as it is.
    pub fn pay_load(
        &mut self,
        value: i64,
        commissions: &HashSet<Uuid>,
        closed: &[NaiveDate],
    ) -> Result<i64, DomainError> {
        let cause = BrokerDebitCause::LoadBack;
        let mut left = value;
        for debit in &mut self.0 {
            let state = &debit.state;
            let asks = !state.declined && state.amount > 0;
            if left == 0 || !asks || !commissions.contains(&state.commission_id) {
                continue;
            }
            if debit.is_settled() || debit.due_months().iter().any(|due| closed.contains(due)) {
                debit.events.push(debit.state.lower(0, true, cause));
            } else {
                let less = left.min(debit.state.amount);
                debit.lower(less, cause)?;
                left -= less;
            }
        }
        Ok(value - left)
    }

    pub fn is_changed(&self) -> bool {
        self.0.iter().any(Debit::is_changed)
    }

    /// Their bills, as the rest of the commit left each and as it is now.
    pub fn bills(&self) -> impl Iterator<Item = (&Title, &Title)> {
        self.0
            .iter()
            .filter_map(|debit| debit.bill_before.as_ref().zip(debit.bill.as_ref()))
    }

    pub fn write(&self, changes: &mut Changes) {
        for debit in self.0.iter().filter(|debit| debit.is_changed()) {
            changes
                .broker_debit_events
                .extend(debit.events.iter().cloned());
            changes
                .titles
                .extend(debit.bill.clone().map(Stored::Changed));
        }
    }

    pub fn json(&self) -> serde_json::Value {
        self.0
            .iter()
            .filter_map(|debit| {
                let last = debit.events.last()?;
                Some(json!({
                    "id": last.proposal_id,
                    "kind": last.kind.as_str(),
                    "cause": last.cause.map(|cause| cause.as_str()),
                    "amount_before": debit.amount_before,
                    "amount_after": last.amount,
                    "title_id": debit.bill.as_ref().map(Title::id),
                }))
            })
            .collect()
    }
}

impl Debit {
    fn is_settled(&self) -> bool {
        self.bill.as_ref().is_some_and(Title::has_settlements)
    }

    fn due_months(&self) -> Vec<NaiveDate> {
        let installments = self.bill.iter().flat_map(Title::installments);
        installments
            .map(|installment| first_of_month(installment.due_on()))
            .collect()
    }

    fn is_changed(&self) -> bool {
        self.taken || !self.events.is_empty()
    }

    fn lower(&mut self, less: i64, cause: BrokerDebitCause) -> Result<(), DomainError> {
        let settled = self.is_settled();
        if less == 0 && (settled || !self.state.to_check) {
            return Ok(());
        }
        self.events.push(self.state.lower(less, settled, cause));
        match self.bill.as_mut().filter(|_| !settled) {
            Some(bill) if self.state.amount == 0 => bill.remove(),
            Some(bill) => take_off(bill, bill.amount() - self.state.amount)?,
            None => {}
        }
        Ok(())
    }
}
