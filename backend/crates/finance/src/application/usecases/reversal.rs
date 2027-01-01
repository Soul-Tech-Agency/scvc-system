use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::Repositories;
use super::brokerage::{
    Book, bill_months, books_json, books_of, books_of_deliveries, brokers, take_back, write_books,
};
use super::commercial::{add_reversals, allocation_commission_origins};
use super::freight::freight_json;
use super::payment_load::{PaidLoad, release_paid_loads};
use super::sale::sale_json;
use super::settlement::settlement_json;
use super::title::title_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::offset::{Offset, ReversalDraft};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::{add_months, first_of_month, today};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// Whether what is left of the bill of an operation undone while paid counts as zero (user, FIN-P3):
/// nobody owes it, and what was paid waits to be returned. No row changes: it is how the bill is read.
pub const UNDONE_LEFT_ZERO_ACTIVE: bool = false;

pub const BILL_UNDONE: &str = "A operação desta conta foi desfeita, então ela não recebe mais pagamentos. Estorne as baixas dela para fechar a conta.";

/// A member's act: dated today, and refused by the commit when today's month is closed.
pub fn asked_by(actor: &Actor, reason: ReversalReason) -> ReversalCause {
    ReversalCause {
        reason,
        settled_on: today(),
        month_closed: false,
        created_by: actor.user_id(),
        offset_id: None,
    }
}

/// An event's: dated when it happened, never refused. A closed month moves it to the first day of
/// the first open month after it (ADR 0042 D2.R 2); only an ended month closes, so that day is
/// never after today.
pub async fn caused_by_event(
    repositories: &Repositories,
    company_id: Uuid,
    reason: ReversalReason,
    happened_on: NaiveDate,
) -> Result<ReversalCause, UseCaseError> {
    let happened_on = happened_on.min(today());
    let happened_in = first_of_month(happened_on);
    let closed = repositories
        .accounts
        .live_month_closes(company_id, happened_in)
        .await?;
    let mut month = happened_in;
    while closed.contains(&month) {
        month = add_months(month, 1);
    }
    let month_closed = month != happened_in;
    Ok(ReversalCause {
        reason,
        settled_on: if month_closed { month } else { happened_on },
        month_closed,
        created_by: None,
        offset_id: None,
    })
}

/// Reverses a generated bill instead of removing it: all of it, or a part of a fixation's: the amount,
/// taken first from the installment of that due date.
pub fn reverse_title(
    mut title: Title,
    cause: ReversalCause,
    sale_id: Option<Uuid>,
    part: Option<(i64, NaiveDate)>,
    changes: &mut Changes,
) -> Result<(), DomainError> {
    let planned = title.reverse(ReversalDraft {
        settled_on: cause.settled_on,
        reason: cause.reason,
        month_closed: cause.month_closed,
        created_by: cause.created_by,
        sale_id,
        amount: part.map(|(amount, _)| amount),
        due_on: part.map(|(_, due_on)| due_on),
    })?;
    changes
        .periods
        .push(PeriodTouch::month(title.company_id(), cause.settled_on));
    changes.offsets.push(Stored::New(planned.offset));
    changes
        .settlements
        .extend(planned.settlements.into_iter().map(Stored::New));
    changes.titles.push(Stored::Changed(title));
    Ok(())
}

fn undone_reason(origin: TitleOrigin) -> Option<ReversalReason> {
    match origin {
        TitleOrigin::Purchase(_) => Some(ReversalReason::PurchaseUndone),
        TitleOrigin::InputPurchase(_) => Some(ReversalReason::InputPurchaseUndone),
        TitleOrigin::Withdrawal(_) => Some(ReversalReason::WithdrawalUndone),
        TitleOrigin::Freight(_) => Some(ReversalReason::FreightUndone),
        TitleOrigin::Sale(_) | TitleOrigin::SaleAllocation(_) => Some(ReversalReason::SaleCanceled),
        _ => None,
    }
}

async fn is_undone(
    repositories: &Repositories,
    company_id: Uuid,
    origin: TitleOrigin,
) -> Result<bool, UseCaseError> {
    if let TitleOrigin::Freight(id) = origin {
        return Ok(repositories
            .input_purchases
            .has_undone_freight(company_id, id)
            .await?);
    }
    Ok(repositories
        .titles
        .origin_statuses(company_id, &[origin])
        .await?
        .into_values()
        .any(|status| status == CommercialStatus::Reverted.as_str()))
}

/// Whether the bill is only waiting for its payments to be reversed, because its operation was
/// undone: reversing the last one retires it, and it never takes another payment.
pub async fn waits_only_for_its_payments(
    repositories: &Repositories,
    title: &Title,
) -> Result<bool, UseCaseError> {
    Ok(undone_reason(title.origin()).is_some()
        && is_undone(repositories, title.company_id(), title.origin()).await?)
}

/// Whether nothing more is owed on the bill, because its operation was undone after a payment.
pub async fn owes_nothing_more(
    repositories: &Repositories,
    title: &Title,
) -> Result<bool, UseCaseError> {
    Ok(!repositories
        .titles
        .undone_bills(title.company_id(), &[title.id()])
        .await?
        .is_empty())
}

/// The bill of an operation undone while paid stays until its last payment is reversed: the act
/// that reverses that payment retires the bill in the same commit, removes the freight an undone
/// input purchase had kept, takes a part of a split sale out of its contract, and undoes the
/// commission of the load. In a fixation's bill, shared by loads, `load` says whose payment it was.
/// A broker's bill whose payment is undone loses what it kept only because of it.
pub async fn retire_undone(
    repositories: &Repositories,
    actor: &Actor,
    load: PaidLoad,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    lower_broker_bills(repositories, actor, changes).await?;
    let mut undone: BTreeMap<Uuid, UndoneShares> = BTreeMap::new();
    let mut fixations: Vec<(Uuid, Uuid, Uuid)> = Vec::new();
    for change in std::mem::take(&mut changes.titles) {
        let title = change.entity();
        let live =
            matches!(change, Stored::Changed(_)) && !title.is_removed() && !title.is_reversed();
        if live && let TitleOrigin::Fixation(id) = title.origin() {
            fixations.push((title.company_id(), id, title.id()));
        }
        let reason = undone_reason(title.origin()).filter(|_| live && !title.has_settlements());
        let Some(reason) = reason else {
            changes.titles.push(change);
            continue;
        };
        if !is_undone(repositories, title.company_id(), title.origin()).await? {
            changes.titles.push(change);
            continue;
        }
        let mut retired = Changes::default();
        reverse_title(
            title.clone(),
            asked_by(actor, reason),
            None,
            None,
            &mut retired,
        )?;
        let mut action = ActionPerformed::new(actor, "finance.title.reverse", "title", title.id())
            .after(json!({ "reversals": reversals_json(&retired) }))
            .subject_ids(title.partner_id());
        action.company_id = Some(title.company_id());
        changes.actions.push(action);
        if let TitleOrigin::Freight(id) = title.origin()
            && let Some(stored) = repositories.freights.find(title.company_id(), id).await?
        {
            let mut freight = stored.clone();
            freight.remove();
            let mut action =
                ActionPerformed::new(actor, "finance.freight.remove", "freight", freight.id())
                    .before(freight_json(&stored))
                    .after(json!({
                        "freight": freight_json(&freight),
                        "title_id": title.id(),
                        "reversals": reversals_json(&retired),
                    }))
                    .subject_ids([freight.carrier_id()]);
            action.company_id = Some(title.company_id());
            changes.actions.push(action);
            changes.freights.push(Stored::Changed(freight));
        }
        let shares = undone.entry(title.company_id()).or_default();
        match title.origin() {
            TitleOrigin::SaleAllocation(id) => shares.parts.push(id),
            TitleOrigin::Sale(id) => shares.sales.push(id),
            _ => {}
        }
        add_reversals(retired, changes);
    }
    if let PaidLoad::Named(load) = load {
        for (company_id, fixation_id, title_id) in fixations {
            let parts = release_paid_loads(
                repositories,
                actor,
                company_id,
                fixation_id,
                title_id,
                load,
                changes,
            )
            .await?;
            let shares = undone.entry(company_id).or_default();
            shares.fixed.extend(&parts);
            shares.parts.extend(parts);
        }
    }
    for (company_id, shares) in undone {
        release_parts(repositories, actor, company_id, &shares, changes).await?;
    }
    Ok(())
}

/// The payments of brokers' bills undone in `changes` take with them what each bill kept only
/// because it was paid: nobody is owed for a load undone before, and one that comes back is owed
/// once. The debits proposed because of those payments, and their bills, go with them.
async fn lower_broker_bills(
    repositories: &Repositories,
    actor: &Actor,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let mut brokerages: BTreeSet<(Uuid, Uuid)> = BTreeSet::new();
    for change in &changes.titles {
        let title = change.entity();
        if matches!(change, Stored::New(_)) || title.is_removed() {
            continue;
        }
        let brokerage_id = match title.origin() {
            TitleOrigin::Brokerage(id) => Some(id),
            TitleOrigin::BrokerDebit(id) => {
                repositories
                    .commissions
                    .brokerage_of_debit(title.company_id(), id)
                    .await?
            }
            _ => None,
        };
        brokerages.extend(brokerage_id.map(|id| (title.company_id(), id)));
    }
    for (company_id, brokerage_id) in brokerages {
        let mut books = books_of(repositories, company_id, &[brokerage_id]).await?;
        for book in &mut books {
            let undone = book.undone_payments(repositories, changes).await?;
            if undone.is_none() && !book.debit_is_freed_by(changes) {
                continue;
            }
            book.unpay(&undone, changes)?;
            book.reconcile()?;
            for (before, after) in book.bill_changes() {
                let name = if after.is_removed() {
                    "finance.title.remove"
                } else {
                    "finance.title.update"
                };
                let mut lowered = title_json(after);
                lowered["commissions"] = json!([book.json()]);
                let mut action = ActionPerformed::new(actor, name, "title", after.id())
                    .before(title_json(before))
                    .after(lowered)
                    .personal_fields(["/description"])
                    .subject_ids(after.partner_id());
                action.company_id = Some(company_id);
                changes.actions.push(action);
            }
        }
        changes.periods.extend(bill_months(&books));
        changes
            .periods
            .extend(books.iter().flat_map(Book::commission_months));
        write_books(&books, changes);
    }
    Ok(())
}

/// What was just retired of undone sales.
#[derive(Default)]
struct UndoneShares {
    parts: Vec<Uuid>,
    /// The sales whose own bill was: the one of a whole load from before its part had its own.
    sales: Vec<Uuid>,
    /// The parts, among those, priced by a fixation.
    fixed: Vec<Uuid>,
}

/// The parts of undone split sales whose bills were just retired leave their contracts. A load given
/// whole to a contract had already left it. The commissions of both are undone: what was paid of one
/// becomes a proposal of the broker's debit, never a charge. A grain-debt charge has only the bill
/// just retired, and ends `Canceled` (ADR 0046 R5.3).
async fn release_parts(
    repositories: &Repositories,
    actor: &Actor,
    company_id: Uuid,
    shares: &UndoneShares,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let parts = &shares.parts;
    let mut sale_ids: BTreeSet<Uuid> = shares.sales.iter().copied().collect();
    sale_ids.extend(
        repositories
            .sales
            .sales_of_allocations(company_id, parts)
            .await?
            .into_values(),
    );
    let mut released = Vec::new();
    let mut contract_ids = Vec::new();
    let mut origins = Vec::new();
    for sale_id in sale_ids {
        let Some(stored) = repositories.sales.find(company_id, sale_id).await? else {
            continue;
        };
        if stored.grain_debt_action_id().is_some() {
            let mut sale = stored.clone();
            sale.undo(false);
            released.push((stored, sale));
            continue;
        }
        if let Some(whole) = stored.whole_allocation() {
            origins.extend(allocation_commission_origins(&stored, whole.id()));
            let mut sale = stored.clone();
            if shares.fixed.contains(&whole.id()) {
                sale.undo(false);
            }
            released.push((stored, sale));
            continue;
        }
        let mut standing = Vec::new();
        for part in stored.allocations().active() {
            if parts.contains(&part.id()) {
                contract_ids.push(part.target_id());
                origins.push(CommissionOrigin::SaleAllocation(part.id()));
            } else {
                standing.push(part.id());
            }
        }
        if standing.len() == stored.allocations().active().len() {
            continue;
        }
        let mut sale = stored.clone();
        sale.end_undone_shares(&standing, true, actor.user_id())?;
        released.push((stored, sale));
    }
    if released.is_empty() {
        return Ok(());
    }

    let cause = asked_by(actor, ReversalReason::SaleCanceled);
    let mut books = books_of_deliveries(repositories, company_id, &origins).await?;
    for book in &mut books {
        book.take_changed_bill(changes);
    }
    take_back(repositories, &mut books, &origins, Some(cause)).await?;
    for book in &mut books {
        book.reconcile()?;
    }
    changes.periods.extend(bill_months(&books));
    contract_ids.sort();
    contract_ids.dedup();
    changes.touched_contracts.extend(
        repositories
            .contracts
            .find_many(company_id, &contract_ids)
            .await?,
    );
    for (stored, sale) in released {
        if sale == stored && books.is_empty() {
            continue;
        }
        let mut action =
            ActionPerformed::new(actor, "finance.sale.allocations.set", "sale", sale.id())
                .before(sale_json(&stored))
                .after(json!({
                    "sale": sale_json(&sale),
                    "commissions": books_json(&books),
                }))
                .subject_ids(sale.buyer_id().into_iter().chain(brokers(&books)));
        action.company_id = Some(company_id);
        changes.actions.push(action);
        if sale != stored {
            changes.sales.push(Stored::Changed(sale));
        }
    }
    write_books(&books, changes);
    Ok(())
}

/// Numbers a receivable after the ones its operation already had, reversed ones included.
pub async fn number_reissue(
    repositories: &Repositories,
    title: &mut Title,
) -> Result<(), UseCaseError> {
    let earlier = repositories
        .titles
        .by_origins_with_history(title.company_id(), &[title.origin()])
        .await?;
    if let Some(last) = earlier.iter().map(Title::origin_seq).max() {
        title.number_after(last)?;
    }
    Ok(())
}

fn reversal_json(offset: &Offset, changes: &Changes) -> serde_json::Value {
    let settlements: Vec<_> = changes
        .settlements
        .iter()
        .map(Stored::entity)
        .filter(|settlement| settlement.offset_id() == Some(offset.id()))
        .collect();
    let title = settlements.first().and_then(|settlement| {
        changes
            .titles
            .iter()
            .map(Stored::entity)
            .find(|title| title.id() == settlement.title_id())
    });
    json!({
        "id": offset.id(),
        "sale_id": offset.sale_id(),
        "amount": offset.amount(),
        "settled_on": offset.settled_on(),
        "reason_code": offset.reason_code().map(|code| code.as_str()),
        "reason": offset.reason(),
        "created_by": offset.created_by(),
        "settlements": settlements.into_iter().map(settlement_json).collect::<Vec<_>>(),
        "title": title.map(title_json),
    })
}

/// The reversals of a commit, for the audit of the act that caused them (ADR 0042 D2.R 6).
pub fn reversals_json(changes: &Changes) -> serde_json::Value {
    json!(
        changes
            .offsets
            .iter()
            .map(Stored::entity)
            .filter(|offset| offset.is_reversal())
            .map(|offset| reversal_json(offset, changes))
            .collect::<Vec<_>>()
    )
}
