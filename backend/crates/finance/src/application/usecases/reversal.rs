use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::Repositories;
use super::commercial::add_reversals;
use super::freight::freight_json;
use super::settlement::settlement_json;
use super::title::title_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::offset::{Offset, ReversalDraft};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::{add_months, first_of_month, today};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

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

/// The bill of an operation undone while paid stays until its last payment is reversed: the act
/// that reverses that payment retires the bill in the same commit, and removes the freight an
/// undone input purchase had kept.
pub async fn retire_undone(
    repositories: &Repositories,
    actor: &Actor,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    for change in std::mem::take(&mut changes.titles) {
        let title = change.entity();
        let reason = undone_reason(title.origin()).filter(|_| {
            matches!(change, Stored::Changed(_))
                && !title.is_removed()
                && !title.is_reversed()
                && !title.has_settlements()
        });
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
        add_reversals(retired, changes);
    }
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
