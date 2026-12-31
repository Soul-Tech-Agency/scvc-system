use std::collections::BTreeMap;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Origin, UseCaseError};
use uuid::Uuid;

use super::period_lock::closed_months;
use super::{Repositories, invalid, rule, system_category};
use crate::application::repositories::traits::unit_of_work::{
    Changes, GuideExit, MonthPayable, MonthlyWithholdingChange,
};
use crate::enterprise::entities::monthly_withholding::{MonthGuide, MonthlyWithholding, describe};
use crate::enterprise::entities::offset::{GuideLeft, Offset};
use crate::enterprise::entities::purchase::{Purchase, PurchaseWithholding};
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::calendar::{first_of_month, format_month};
use crate::enterprise::value_objects::competence::PendingReason;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::withholding_reason::WithholdingReason;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

/// What leaves an unpaid guide is written on it as a reversal, and its amount stays. While `false`
/// the guide shrinks in place, as before.
pub const GUIDE_REVERSAL_ACTIVE: bool = false;
/// A purchase of a month whose guide has a payment opens another guide. While `false` that guide
/// grows, as before.
pub const SECOND_GUIDE_ACTIVE: bool = false;

pub async fn choose_taxes(
    repositories: &Repositories,
    company_id: Uuid,
    producer_id: Uuid,
    requested: Option<&[Uuid]>,
) -> Result<Vec<WithholdingTax>, UseCaseError> {
    let Some(ids) = requested else {
        return Ok(repositories
            .withholding_taxes
            .of_producer(company_id, producer_id)
            .await?
            .into_iter()
            .filter(|producer_tax| producer_tax.tax.withheld_for(producer_tax.setting))
            .map(|producer_tax| producer_tax.tax)
            .collect());
    };
    let mut unique = ids.to_vec();
    unique.sort();
    unique.dedup();
    if unique.len() != ids.len() {
        return Err(invalid(
            "withholding_tax_ids",
            "Um imposto foi informado mais de uma vez.",
        ));
    }
    if unique.is_empty() {
        return Ok(Vec::new());
    }
    let taxes = repositories
        .withholding_taxes
        .find_many(company_id, &unique)
        .await?;
    if taxes.len() != unique.len() {
        return Err(UseCaseError::NotFound("withholding_tax"));
    }
    Ok(taxes)
}

pub fn required_reason(
    field: &'static str,
    question: &str,
    reason: Option<&str>,
) -> Result<WithholdingReason, UseCaseError> {
    match reason.filter(|reason| !reason.trim().is_empty()) {
        Some(reason) => Ok(WithholdingReason::parse(field, reason)?),
        None => Err(invalid(field, question)),
    }
}

/// Checks the taxes a purchase was `expected` to withhold and doesn't: each one that left needs
/// a reason, which stays on the purchase, and the answer is the notice that tells the owner.
/// `without_note` is its own reason and tells nobody.
pub fn explain_left_out(
    actor: &Actor,
    purchase: &mut Purchase,
    expected: &[(Uuid, String)],
    reason: Option<&str>,
) -> Result<Option<WithholdingNotice>, UseCaseError> {
    if purchase.producer_note() == Some(ProducerNote::WithoutNote) {
        return Ok(None);
    }
    let mut left: Vec<&str> = expected
        .iter()
        .filter(|(tax_id, _)| {
            !purchase.withholdings().iter().any(|withholding| {
                withholding.tax_id() == *tax_id
                    && withholding.status() != WithholdingStatus::Reverted
            })
        })
        .map(|(_, name)| name.as_str())
        .collect();
    if left.is_empty() {
        return Ok(None);
    }
    left.sort_unstable();
    let reason = required_reason(
        "withholding_reason",
        "Diga por que esta compra fica sem o imposto.",
        reason,
    )?;
    purchase.explain_withholdings(&reason);
    Ok(Some(WithholdingNotice::new(
        actor.company_id(),
        &left,
        WithholdingChange::TaxRemoved {
            purchase_id: purchase.id(),
            reason,
        },
        actor.user_id(),
    )))
}

/// The purchase's record keeps the names of the taxes left out: the notice leaves the bell.
pub fn left_out_path(notice: &Option<WithholdingNotice>) -> Option<String> {
    notice.as_ref().map(|_| "/taxes_not_withheld".to_string())
}

pub fn named(taxes: &[WithholdingTax]) -> Vec<(Uuid, String)> {
    taxes
        .iter()
        .map(|tax| (tax.id(), tax.name().to_string()))
        .collect()
}

fn counted(purchase: &Purchase) -> BTreeMap<Uuid, i64> {
    purchase
        .withholdings()
        .iter()
        .filter(|withholding| withholding.status() == WithholdingStatus::Withheld)
        .filter_map(|withholding| Some((withholding.tax_id(), withholding.amount()?)))
        .collect()
}

pub fn added(purchase: &Purchase) -> Vec<(Uuid, i64)> {
    counted(purchase).into_iter().collect()
}

/// The guide the purchase's amount of this tax is on: the one it names, or its month's first.
async fn own_guide(
    repositories: &Repositories,
    purchase: &Purchase,
    tax_id: Uuid,
) -> Result<Option<MonthGuide>, UseCaseError> {
    let company_id = purchase.company_id();
    let Some(month) = repositories
        .monthly_withholdings
        .find(
            company_id,
            tax_id,
            first_of_month(purchase.competence().month()),
        )
        .await?
    else {
        return Ok(None);
    };
    let named = purchase
        .withholdings()
        .iter()
        .find(|withholding| withholding.tax_id() == tax_id)
        .and_then(PurchaseWithholding::guide_title_id);
    let Some(title) = repositories
        .titles
        .by_origins_with_history(company_id, &[TitleOrigin::MonthlyWithholding(month.id())])
        .await?
        .into_iter()
        .find(|title| named.is_none_or(|id| id == title.id()))
    else {
        return Ok(None);
    };
    let reversed = reversed_of(repositories, company_id, &[title.id()])
        .await?
        .into_values()
        .sum();
    Ok(Some(MonthGuide { title, reversed }))
}

/// What reversals took from each of these titles.
pub async fn reversed_of(
    repositories: &Repositories,
    company_id: Uuid,
    title_ids: &[Uuid],
) -> Result<BTreeMap<Uuid, i64>, UseCaseError> {
    let mut reversed = BTreeMap::new();
    for share in repositories
        .settlements
        .not_charged_shares(company_id, title_ids)
        .await?
    {
        *reversed.entry(share.title_id).or_default() += share.reversed;
    }
    Ok(reversed)
}

/// The audit of a reversal on a month's guide.
pub fn guide_reversal_action(
    origin: &impl Origin,
    guide_id: Uuid,
    payee_id: Uuid,
    offset: &Offset,
) -> ActionPerformed {
    ActionPerformed::new(origin, "finance.title.reverse", "title", guide_id)
        .after(json!({
            "reversals": [{
                "id": offset.id(),
                "purchase_id": offset.purchase_id(),
                "amount": offset.amount(),
                "settled_on": offset.settled_on(),
                "reason_code": offset.reason_code().map(|code| code.as_str()),
                "reason": offset.reason(),
                "created_by": offset.created_by(),
            }],
        }))
        .subject_ids([payee_id])
}

/// What the purchase has on its months' guides: a `Reverted` amount is still on its guide.
fn on_guides(purchase: &Purchase) -> BTreeMap<Uuid, i64> {
    purchase
        .withholdings()
        .iter()
        .filter(|withholding| withholding.counts())
        .filter_map(|withholding| Some((withholding.tax_id(), withholding.amount()?)))
        .collect()
}

/// The guide each tax's amount leaves by a reversal.
pub type LeftGuides = BTreeMap<Uuid, Uuid>;

/// The months' differences of a tax change, and the guides they leave by a reversal. A guide already paid in part never shrinks (user,
/// 2026-12-28): the tax taken off stays on `after` as `Reverted`, on that guide. One the change
/// would leave below what was paid is refused. While `second_guide`, so is a larger amount on a guide
/// with a payment: no version puts only the difference on another one yet (FIN-P7). An amount that
/// is on two guides never changes here.
pub async fn changed(
    repositories: &Repositories,
    before: &Purchase,
    after: &mut Purchase,
    guide_reversal: bool,
    second_guide: bool,
) -> Result<(Vec<(Uuid, i64)>, LeftGuides), UseCaseError> {
    let had = on_guides(before);
    let mut deltas = on_guides(after);
    for (tax_id, amount) in &had {
        *deltas.entry(*tax_id).or_default() -= amount;
    }
    let month = after.competence().month();
    let mut changed = Vec::new();
    let mut left = LeftGuides::new();
    for (tax_id, delta) in deltas {
        if delta == 0 {
            continue;
        }
        let withholding = before
            .withholdings()
            .iter()
            .find(|withholding| withholding.tax_id() == tax_id);
        if let Some(split) = withholding.filter(|withholding| withholding.has_parts()) {
            return Err(rule(
                "withholding_month_settled",
                &format!(
                    "O {} desta compra está em mais de uma guia de {}, e o sistema ainda não muda esse valor. Nada foi alterado. Acerte a diferença com o contador.",
                    split.name(),
                    format_month(month)
                ),
            ));
        }
        if delta > 0
            && had.get(&tax_id).is_some_and(|amount| *amount > 0)
            && own_guide(repositories, before, tax_id)
                .await?
                .is_some_and(|guide| guide.is_followed(second_guide))
        {
            let name = withholding.map_or("imposto", |withholding| withholding.name());
            return Err(rule(
                "withholding_month_settled",
                &format!(
                    "A guia do {name} de {} já tem pagamento e inclui esta compra. O sistema ainda não cobra só a diferença em outra guia, então nada foi alterado. Acerte a diferença com o contador.",
                    format_month(month)
                ),
            ));
        }
        if delta < 0 {
            let guide = own_guide(repositories, before, tax_id)
                .await?
                .filter(|guide| guide.can_lose(-delta, guide_reversal));
            let (Some(withholding), Some(guide)) = (withholding, guide) else {
                let name = withholding.map_or("imposto", |withholding| withholding.name());
                return Err(rule(
                    "withholding_month_settled",
                    &format!(
                        "O {name} de {} já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra.",
                        format_month(month)
                    ),
                ));
            };
            if guide.paid() > 0 {
                after.keep_reverted(withholding);
                continue;
            }
            if guide.loses_by_reversal(guide_reversal) {
                left.insert(tax_id, guide.title.id());
            }
        }
        changed.push((tax_id, delta));
    }
    Ok((changed, left))
}

/// Makes what leaves each of these guides a reversal, with `cause`'s date and author, and records
/// it on the guide.
pub fn leave_by_reversal(
    actor: &Actor,
    cause: ReversalCause,
    left: &LeftGuides,
    months: &mut [MonthlyWithholdingChange],
    changes: &mut Changes,
) {
    let why = match cause.reason {
        ReversalReason::PurchaseUndone | ReversalReason::PurchaseRejected => {
            GuideLeft::PurchaseUndone
        }
        _ => GuideLeft::TaxChanged,
    };
    for change in months {
        let Some(guide_id) = left.get(&change.month.tax_id()).copied() else {
            continue;
        };
        let company_id = change.month.company_id();
        let offset = Offset::off_guide(company_id, change.purchase_id, -change.delta, why, cause);
        changes
            .periods
            .push(PeriodTouch::month(company_id, cause.settled_on));
        changes.actions.push(guide_reversal_action(
            actor,
            guide_id,
            change.month.payee_id(),
            &offset,
        ));
        change.exit = Some(GuideExit { guide_id, offset });
    }
}

/// Takes an undone purchase's withholdings out of their month. The stock already undid it, so
/// nothing is refused here: in a closed month they stay where they are and the purchase waits, in
/// sight, for the owner's recompute after the reopen. So it does with an amount on two guides, which
/// no version takes out yet. A guide with anything paid never shrinks (user, 2026-12-28): the amount
/// stays on it as `Reverted`.
pub async fn cancel(
    repositories: &Repositories,
    actor: &Actor,
    purchase: &mut Purchase,
    cause: ReversalCause,
    guide_reversal: bool,
    changes: &mut Changes,
) -> Result<Vec<MonthlyWithholdingChange>, UseCaseError> {
    if counted(purchase).values().any(|amount| *amount > 0) {
        let month = purchase.competence().month();
        if !closed_months(repositories, purchase.company_id(), &[month])
            .await?
            .is_empty()
        {
            purchase.hold_withholdings(PendingReason::HeldPeriodClosed);
            return Ok(Vec::new());
        }
        if purchase
            .withholdings()
            .iter()
            .any(PurchaseWithholding::has_parts)
        {
            purchase.hold_withholdings(PendingReason::HeldLeavingSettled);
            return Ok(Vec::new());
        }
        changes
            .periods
            .push(PeriodTouch::month(purchase.company_id(), month));
    }
    let mut reverted = Vec::new();
    let mut deltas = Vec::new();
    let mut left = LeftGuides::new();
    for (tax_id, amount) in counted(purchase) {
        if amount <= 0 {
            continue;
        }
        let guide = own_guide(repositories, purchase, tax_id)
            .await?
            .filter(|guide| guide.paid() == 0 && guide.can_lose(amount, guide_reversal));
        if let Some(guide) = guide {
            deltas.push((tax_id, -amount));
            if guide.loses_by_reversal(guide_reversal) {
                left.insert(tax_id, guide.title.id());
            }
        } else {
            reverted.push(tax_id);
        }
    }
    purchase.cancel_withholdings(&reverted);
    let mut months = month_changes(repositories, actor, purchase, &deltas).await?;
    leave_by_reversal(actor, cause, &left, &mut months, changes);
    Ok(months)
}

pub async fn month_changes(
    repositories: &Repositories,
    actor: &Actor,
    purchase: &Purchase,
    deltas: &[(Uuid, i64)],
) -> Result<Vec<MonthlyWithholdingChange>, UseCaseError> {
    let deltas: Vec<(Uuid, i64)> = deltas
        .iter()
        .copied()
        .filter(|(_, delta)| *delta != 0)
        .collect();
    if deltas.is_empty() {
        return Ok(Vec::new());
    }
    let company_id = actor.company_id();
    let ids: Vec<Uuid> = deltas.iter().map(|(tax_id, _)| *tax_id).collect();
    let taxes = repositories
        .withholding_taxes
        .find_many(company_id, &ids)
        .await?;
    let category = if deltas.iter().any(|(_, delta)| *delta > 0) {
        Some(system_category(repositories, actor, SystemCategory::WithheldTax).await?)
    } else {
        None
    };
    let month_date = first_of_month(purchase.competence().month());
    let mut changes = Vec::new();
    for (tax_id, delta) in deltas {
        let tax = taxes
            .iter()
            .find(|tax| tax.id() == tax_id)
            .ok_or(UseCaseError::NotFound("withholding_tax"))?;
        let month = repositories
            .monthly_withholdings
            .find(company_id, tax_id, month_date)
            .await?
            .unwrap_or_else(|| MonthlyWithholding::new(tax, month_date));
        changes.push(MonthlyWithholdingChange {
            purchase_id: purchase.id(),
            month,
            delta,
            payable: category
                .as_ref()
                .filter(|_| delta > 0)
                .map(|category| MonthPayable {
                    description: describe(tax.name(), month_date),
                    category_id: category.id(),
                }),
            exit: None,
        });
    }
    Ok(changes)
}

pub fn months_json(changes: &[MonthlyWithholdingChange]) -> serde_json::Value {
    json!(
        changes
            .iter()
            .map(|change| json!({
                "month_id": change.month.id(),
                "tax_id": change.month.tax_id(),
                "month": change.month.month(),
                "payee_id": change.month.payee_id(),
                "delta": change.delta,
            }))
            .collect::<Vec<_>>()
    )
}

pub fn payees(changes: &[MonthlyWithholdingChange]) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = changes
        .iter()
        .map(|change| change.month.payee_id())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

pub fn name_paths(purchase: &Purchase, prefix: &str) -> Vec<String> {
    (0..purchase.withholdings().len())
        .map(|index| format!("{prefix}/withholdings/{index}/name"))
        .chain(
            purchase
                .withholding_reason()
                .map(|_| format!("{prefix}/withholding_reason")),
        )
        .collect()
}
