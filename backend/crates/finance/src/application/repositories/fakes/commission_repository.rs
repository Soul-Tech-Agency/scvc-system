use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::commission_repository::{
    BrokerDebitFilter, BrokerDebitLine, CommissionFilter, CommissionPage, CommissionRepository,
    CommissionTotals,
};
use crate::enterprise::entities::broker_debit::{BrokerDebit, BrokerDebitEvent};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::commission::{
    Commission, CommissionLoad, CommissionMark, paid_shares, settled_of_live,
};
use crate::enterprise::entities::commission_reversal::{BrokerDebitProposal, CommissionReversal};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::broker_debit::{BrokerDebitEventKind, BrokerDebitStatus};
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

fn settled_shares(state: &State, company_id: Uuid) -> HashMap<Uuid, i64> {
    let mut paid: HashMap<Uuid, i64> = HashMap::new();
    for title in state.titles.iter().filter(|title| !title.is_removed()) {
        if let TitleOrigin::Brokerage(id) = title.origin() {
            let of_bill = state
                .commissions
                .iter()
                .filter(|commission| commission.brokerage_id() == id);
            paid.insert(id, settled_of_live(title, of_bill));
        }
    }
    paid_shares(
        state
            .commissions
            .iter()
            .filter(|commission| commission.company_id() == company_id),
        &paid,
        &live_marks(state, company_id),
    )
}

fn live_marks(state: &State, company_id: Uuid) -> Vec<CommissionMark> {
    state
        .commission_marks
        .iter()
        .filter(|mark| {
            mark.company_id == company_id
                && state.settlements.iter().any(|settlement| {
                    settlement.id() == mark.settlement_id && settlement.deleted_at().is_none()
                })
        })
        .copied()
        .collect()
}

/// What a live encontro settled of each commission: the same oldest-first split, of that money only.
fn encontro_shares(state: &State, company_id: Uuid) -> HashMap<Uuid, i64> {
    let paid: HashMap<Uuid, i64> = state
        .titles
        .iter()
        .filter(|title| !title.is_removed())
        .filter_map(|title| {
            let TitleOrigin::Brokerage(id) = title.origin() else {
                return None;
            };
            let settled = state
                .settlements
                .iter()
                .filter(|settlement| {
                    settlement.title_id() == title.id() && !settlement.is_removed()
                })
                .filter(|settlement| {
                    state.offsets.iter().any(|offset| {
                        settlement.offset_id() == Some(offset.id())
                            && offset.purpose() == OffsetPurpose::Encontro
                    })
                })
                .map(|settlement| settlement.amount())
                .sum::<i64>();
            Some((id, settled))
        })
        .collect();
    paid_shares(
        state
            .commissions
            .iter()
            .filter(|commission| commission.company_id() == company_id),
        &paid,
        &[],
    )
}

fn totals(state: &State, company_id: Uuid, listed: &[Commission]) -> CommissionTotals {
    let shares = settled_shares(state, company_id);
    let by_encontro = encontro_shares(state, company_id);
    let dated = |commission: &Commission| {
        state
            .brokerages
            .iter()
            .find(|brokerage| brokerage.id() == commission.brokerage_id())
            .and_then(Brokerage::due_on)
            .is_some()
    };
    let mut totals = CommissionTotals::default();
    for commission in listed
        .iter()
        .filter(|commission| commission.status().counts())
    {
        let value = commission.counted();
        totals.earned += value;
        if dated(commission) {
            let share = shares.get(&commission.id()).copied().unwrap_or(0);
            totals.settled += share;
            totals.settled_by_encontro += by_encontro
                .get(&commission.id())
                .map_or(0, |offset| share.min(*offset));
            totals.open += value - share;
        } else {
            totals.without_due_date += value;
        }
    }
    totals
}

fn load_of(state: &State, commission: &Commission) -> Option<CommissionLoad> {
    let reversal = state
        .commission_reversals
        .iter()
        .find(|reversal| reversal.commission_id() == commission.id());
    if reversal.is_some_and(|reversal| reversal.reason_code() == ReversalReason::NotCharged) {
        return None;
    }
    let holds = |sale: &Sale, part: Uuid| {
        let active = sale.allocations().active();
        active.iter().any(|allocation| allocation.id() == part)
    };
    let sale = state.sales.iter().find(|sale| match commission.origin() {
        CommissionOrigin::Sale(id) => sale.id() == id,
        CommissionOrigin::SaleAllocation(id) => {
            holds(sale, id) || state.allocation_sales.get(&id) == Some(&sale.id())
        }
        _ => false,
    });
    if let Some(sale) = sale {
        let part = match commission.origin() {
            CommissionOrigin::SaleAllocation(id) => Some(id),
            _ => None,
        };
        return Some(CommissionLoad {
            id: sale.ticket_id().unwrap_or(sale.id()),
            undone: reversal.is_some()
                || part.is_some_and(|id| !holds(sale, id))
                || !sale.stands(part),
            undone_at: reversal.map(CommissionReversal::created_at),
        });
    }
    let CommissionOrigin::Purchase(id) = commission.origin() else {
        return None;
    };
    let purchase = state
        .purchases
        .iter()
        .find(|purchase| purchase.id() == id)?;
    Some(CommissionLoad {
        id,
        undone: purchase.is_undone(),
        undone_at: state
            .titles
            .iter()
            .filter(|title| title.origin() == TitleOrigin::Purchase(id))
            .filter_map(|title| title.reversed_by_offset_id())
            .filter_map(|offset_id| state.offsets.iter().find(|offset| offset.id() == offset_id))
            .map(|offset| offset.created_at())
            .max(),
    })
}

fn debit_status(events: &[BrokerDebitEvent]) -> BrokerDebitStatus {
    if events.last().map(|event| event.kind) == Some(BrokerDebitEventKind::Canceled) {
        return BrokerDebitStatus::Canceled;
    }
    events
        .iter()
        .rev()
        .find_map(|event| match event.kind {
            BrokerDebitEventKind::Confirmed => Some(BrokerDebitStatus::Confirmed),
            BrokerDebitEventKind::Declined => Some(BrokerDebitStatus::Declined),
            BrokerDebitEventKind::Reopened => Some(BrokerDebitStatus::Waiting),
            _ => None,
        })
        .unwrap_or(BrokerDebitStatus::Waiting)
}

fn debit_line(state: &State, proposal: &BrokerDebitProposal) -> Option<BrokerDebitLine> {
    let reversal = state
        .commission_reversals
        .iter()
        .find(|reversal| reversal.id() == proposal.commission_reversal_id())?;
    let commission = state
        .commissions
        .iter()
        .find(|commission| commission.id() == proposal.commission_id())?;
    let brokerage = state
        .brokerages
        .iter()
        .find(|brokerage| brokerage.id() == proposal.brokerage_id())?;
    let part = match commission.origin() {
        CommissionOrigin::SaleAllocation(id) => Some(id),
        _ => None,
    };
    let held = |sale: &Sale| {
        let active = sale.allocations().active();
        let held = active
            .iter()
            .find(|allocation| Some(allocation.id()) == part);
        held.map(|allocation| allocation.quantity())
    };
    let sale = state.sales.iter().find(|sale| match commission.origin() {
        CommissionOrigin::Sale(id) => sale.id() == id,
        CommissionOrigin::SaleAllocation(id) => {
            held(sale).is_some() || state.allocation_sales.get(&id) == Some(&sale.id())
        }
        _ => false,
    })?;
    let events: Vec<BrokerDebitEvent> = state
        .broker_debit_events
        .iter()
        .filter(|event| event.proposal_id == proposal.id())
        .cloned()
        .collect();
    Some(BrokerDebitLine {
        proposal_id: proposal.id(),
        status: debit_status(&events),
        broker_id: proposal.broker_id(),
        contract_id: brokerage.contract_id(),
        sale_id: sale.id(),
        sold_on: commission.earned_on(),
        quantity: held(sale).unwrap_or(sale.quantity()),
        undone_on: reversal.reversed_on(),
        undone_reason: reversal.reason_code(),
        commission_amount: reversal.amount(),
        proposed_amount: proposal.amount(),
        created_at: proposal.created_at(),
        events,
    })
}

#[async_trait]
impl CommissionRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Commission>, RepositoryError> {
        Ok(self
            .state()
            .commissions
            .iter()
            .find(|commission| commission.company_id() == company_id && commission.id() == id)
            .cloned())
    }

    async fn of_brokerages(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<Vec<Commission>, RepositoryError> {
        Ok(self
            .state()
            .commissions
            .iter()
            .filter(|commission| {
                commission.company_id() == company_id
                    && brokerage_ids.contains(&commission.brokerage_id())
            })
            .cloned()
            .collect())
    }

    async fn of_deliveries(
        &self,
        company_id: Uuid,
        origins: &[CommissionOrigin],
    ) -> Result<Vec<Commission>, RepositoryError> {
        Ok(self
            .state()
            .commissions
            .iter()
            .filter(|commission| {
                commission.company_id() == company_id && origins.contains(&commission.origin())
            })
            .cloned()
            .collect())
    }

    async fn not_charged(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let state = self.state();
        Ok(state
            .commission_reversals
            .iter()
            .filter(|reversal| reversal.reason_code() == ReversalReason::NotCharged)
            .map(CommissionReversal::commission_id)
            .filter(|id| {
                state.commissions.iter().any(|commission| {
                    commission.id() == *id
                        && commission.company_id() == company_id
                        && brokerage_ids.contains(&commission.brokerage_id())
                })
            })
            .collect())
    }

    async fn loads(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CommissionLoad>, RepositoryError> {
        let state = self.state();
        Ok(state
            .commissions
            .iter()
            .filter(|commission| {
                commission.company_id() == company_id
                    && brokerage_ids.contains(&commission.brokerage_id())
            })
            .filter_map(|commission| Some((commission.id(), load_of(&state, commission)?)))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommissionFilter,
        page: &PageRequest,
    ) -> Result<CommissionPage, RepositoryError> {
        let state = self.state();
        let brokerage_of = |commission: &Commission| {
            state
                .brokerages
                .iter()
                .find(|brokerage| brokerage.id() == commission.brokerage_id())
        };
        let mut listed: Vec<Commission> = state
            .commissions
            .iter()
            .filter(|commission| commission.company_id() == company_id)
            .filter(|commission| {
                let brokerage = brokerage_of(commission);
                filter
                    .broker_id
                    .is_none_or(|id| brokerage.is_some_and(|b| b.broker_id() == id))
                    && filter
                        .contract_id
                        .is_none_or(|id| brokerage.is_some_and(|b| b.contract_id() == id))
                    && filter
                        .brokerage_id
                        .is_none_or(|id| commission.brokerage_id() == id)
                    && filter
                        .status
                        .is_none_or(|status| commission.status() == status)
                    && filter.period.contains(commission.earned_on())
            })
            .cloned()
            .collect();
        listed.sort_by_key(|commission| {
            std::cmp::Reverse((
                commission.earned_on(),
                commission.created_at(),
                commission.id(),
            ))
        });
        let totals = totals(&state, company_id, &listed);
        drop(state);
        let page = paginate(listed, page);
        Ok(CommissionPage {
            items: page.items,
            total: page.total,
            totals,
        })
    }

    async fn last_undone_at(
        &self,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        let state = self.state();
        let proposed = state
            .broker_debit_proposals
            .iter()
            .filter(|proposal| {
                proposal.company_id() == company_id && proposal.brokerage_id() == brokerage_id
            })
            .map(BrokerDebitProposal::created_at)
            .max();
        let reversed = state
            .commission_reversals
            .iter()
            .filter(|reversal| {
                reversal.company_id() == company_id
                    && reversal.had_payment()
                    && state.commissions.iter().any(|commission| {
                        commission.id() == reversal.commission_id()
                            && commission.brokerage_id() == brokerage_id
                    })
            })
            .map(CommissionReversal::created_at)
            .max();
        Ok(proposed.max(reversed))
    }

    async fn broker_debits(
        &self,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Vec<BrokerDebit>, RepositoryError> {
        let state = self.state();
        Ok(state
            .broker_debit_proposals
            .iter()
            .filter(|proposal| {
                proposal.company_id() == company_id && proposal.brokerage_id() == brokerage_id
            })
            .map(|proposal| {
                let mut debit = BrokerDebit {
                    proposal_id: proposal.id(),
                    company_id,
                    commission_id: proposal.commission_id(),
                    created_at: proposal.created_at(),
                    amount: proposal.amount(),
                    seq: 0,
                    declined: false,
                    to_check: false,
                };
                for event in state
                    .broker_debit_events
                    .iter()
                    .filter(|event| event.proposal_id == proposal.id())
                {
                    debit.follow(event);
                }
                debit
            })
            .collect())
    }

    fn pays_loads_with_debits(&self) -> bool {
        self.state().pays_loads_with_debits
    }

    async fn list_broker_debits(
        &self,
        company_id: Uuid,
        filter: &BrokerDebitFilter,
        page: &PageRequest,
    ) -> Result<Page<BrokerDebitLine>, RepositoryError> {
        let state = self.state();
        let mut lines: Vec<BrokerDebitLine> = state
            .broker_debit_proposals
            .iter()
            .filter(|proposal| proposal.company_id() == company_id)
            .filter_map(|proposal| debit_line(&state, proposal))
            .filter(|line| {
                let last = line.events.last().map(|event| event.kind);
                filter.proposal_id.is_none_or(|id| line.proposal_id == id)
                    && filter.broker_id.is_none_or(|id| line.broker_id == id)
                    && filter.status.is_none_or(|status| line.status == status)
                    && (!filter.to_check
                        || (line.status == BrokerDebitStatus::Confirmed
                            && last == Some(BrokerDebitEventKind::ToCheck)))
            })
            .collect();
        lines.sort_by_key(|line| std::cmp::Reverse((line.created_at, line.proposal_id)));
        Ok(paginate(lines, page))
    }

    async fn brokerage_of_debit(
        &self,
        company_id: Uuid,
        proposal_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(self
            .state()
            .broker_debit_proposals
            .iter()
            .find(|proposal| proposal.company_id() == company_id && proposal.id() == proposal_id)
            .map(BrokerDebitProposal::brokerage_id))
    }

    async fn paid_marks(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<Vec<CommissionMark>, RepositoryError> {
        let state = self.state();
        Ok(live_marks(&state, company_id)
            .into_iter()
            .filter(|mark| {
                state.commissions.iter().any(|commission| {
                    commission.id() == mark.commission_id
                        && brokerage_ids.contains(&commission.brokerage_id())
                })
            })
            .collect())
    }
}
