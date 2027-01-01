use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_person;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::not_charged::{offset_summary, title_summary};
use crate::application::usecases::paid_by_other::check_reversal;
use crate::application::usecases::payment_load::PaidLoad;
use crate::application::usecases::reversal::retire_undone;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{Ports, Repositories, period_lock};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

/// The reason kept when a deduction comes back with its load, with nobody asked for one.
const LOAD_UNDONE: &str = "A carga foi desfeita e o abatimento do adiantamento voltou junto.";

/// The live deductions of these bills, their sum, and the sum of all that settles the bills. What
/// left a fixation's bill with a load settles nothing.
async fn deductions(
    repositories: &Repositories,
    company_id: Uuid,
    title_ids: &[Uuid],
) -> Result<(Vec<Offset>, i64, i64), UseCaseError> {
    let mut settled = Vec::new();
    for id in title_ids {
        settled.extend(repositories.settlements.of_title(company_id, *id).await?);
    }
    let mut ids: Vec<Uuid> = settled
        .iter()
        .filter_map(|settlement| settlement.offset_id())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let mut offsets = if ids.is_empty() {
        Vec::new()
    } else {
        repositories.settlements.offsets(company_id, &ids).await?
    };
    let reversals: Vec<Uuid> = offsets
        .iter()
        .filter(|offset| offset.is_reversal())
        .map(Offset::id)
        .collect();
    offsets.retain(|offset| offset.purpose() == OffsetPurpose::ContractAdvance);
    offsets.sort_by_key(Offset::id);
    let deducted = settled
        .iter()
        .filter(|settlement| {
            offsets
                .iter()
                .any(|offset| Some(offset.id()) == settlement.offset_id())
        })
        .map(|settlement| settlement.amount())
        .sum();
    let all = settled
        .iter()
        .filter(|settlement| {
            settlement
                .offset_id()
                .is_none_or(|id| !reversals.contains(&id))
        })
        .map(|settlement| settlement.amount())
        .sum();
    Ok((offsets, deducted, all))
}

/// Whether deductions are all that settles these bills.
pub async fn only_deducted(
    repositories: &Repositories,
    company_id: Uuid,
    title_ids: &[Uuid],
) -> Result<bool, UseCaseError> {
    let (offsets, deducted, all) = deductions(repositories, company_id, title_ids).await?;
    Ok(!offsets.is_empty() && deducted == all)
}

/// The deductions of the bill of a load being undone go back to the contract with it, unless
/// something else settles the bill too: then nothing changes. Answers the months they are dated
/// in, for who may refuse a closed one; the stock's event may not. Whoever `by` leaves out is
/// kept as the nil id.
pub async fn give_back_deductions(
    repositories: &Repositories,
    actor: &Actor,
    by: Option<Uuid>,
    title: &mut Title,
    changes: &mut Changes,
) -> Result<Vec<PeriodTouch>, UseCaseError> {
    if title.settled() == 0 || title.is_reimbursed() {
        return Ok(Vec::new());
    }
    let company_id = actor.company_id();
    let (offsets, deducted, _) = deductions(repositories, company_id, &[title.id()]).await?;
    if deducted != title.settled() {
        return Ok(Vec::new());
    }
    let mut months = Vec::with_capacity(offsets.len());
    for offset in offsets {
        months.push(PeriodTouch::month(company_id, offset.settled_on()));
        take_back(
            repositories,
            actor,
            title,
            offset,
            by.unwrap_or_default(),
            NotChargedReason::parse_reversal(LOAD_UNDONE)?,
            changes,
        )
        .await?;
    }
    Ok(months)
}

/// Opens the bill again and gives one deduction's amount back to its advance, all in `changes` but
/// the bill.
async fn take_back(
    repositories: &Repositories,
    actor: &Actor,
    title: &mut Title,
    mut offset: Offset,
    by: Uuid,
    reason: NotChargedReason,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let company_id = actor.company_id();
    let line = repositories
        .contracts
        .advance_of_offset(company_id, offset.id())
        .await?
        .ok_or(UseCaseError::NotFound("offset"))?;
    let mut entry = line
        .moves
        .iter()
        .map(|used| &used.entry)
        .find(|entry| entry.is_live() && entry.takes(offset.id()))
        .cloned()
        .ok_or(UseCaseError::NotFound("offset"))?;
    for mut settlement in repositories
        .settlements
        .of_offset(company_id, offset.id())
        .await?
    {
        title.unsettle(settlement.installment_number(), settlement.amount())?;
        settlement.remove(reason.as_str());
        changes.settlements.push(Stored::Changed(settlement));
    }
    entry.reverse(by, reason.as_str());

    let mut people = repositories
        .contracts
        .people(company_id, &[line.advance.contract_id])
        .await?;
    people.extend(title.partner_id());
    people.sort_unstable();
    people.dedup();
    changes.actions.push(
        ActionPerformed::new(
            actor,
            "finance.contract_advance.undo_deduction",
            "contract",
            line.advance.contract_id,
        )
        .after(json!({
            "advance_id": line.advance.id,
            "title": title_summary(title),
            "offset": offset_summary(&offset),
            "amount": entry.amount,
            "reversal_reason": reason.as_str(),
        }))
        .personal_fields(["/title/description", "/reversal_reason"])
        .read_permission("title:read")
        .subject_ids(people),
    );
    offset.reverse(by, reason, Utc::now());
    changes.offsets.push(Stored::Changed(offset));
    changes.contract_advance_moves.push(Stored::Changed(entry));
    Ok(())
}

/// Opens the bill again and gives the amount back to the advance. It works with the advances turned
/// off, so nothing that was done stays without a way back. In a fixation's bill with an undone load,
/// `load` says whose it was. Answers the bill's id.
pub async fn undo_deduction(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    offset: Offset,
    reason: &str,
    version: i64,
    load: Option<Uuid>,
) -> Result<Uuid, UseCaseError> {
    let user_id = require_person(actor, "settlement:delete")?;
    let reason = NotChargedReason::parse_reversal(reason)?;
    let company_id = actor.company_id();
    let settlements = repositories
        .settlements
        .of_offset(company_id, offset.id())
        .await?;
    let title_id = settlements
        .first()
        .map(|settlement| settlement.title_id())
        .ok_or(UseCaseError::NotFound("offset"))?;
    let mut title = repositories
        .titles
        .find(company_id, title_id)
        .await?
        .ok_or(UseCaseError::NotFound("title"))?;
    check_version(&title, Some(version))?;
    for settlement in &settlements {
        check_reversal(repositories, ports, actor, &title, settlement).await?;
    }
    let mut changes = Changes::default();
    changes
        .periods
        .push(PeriodTouch::month(company_id, offset.settled_on()));
    take_back(
        repositories,
        actor,
        &mut title,
        offset,
        user_id,
        reason,
        &mut changes,
    )
    .await?;
    changes.titles.push(Stored::Changed(title));
    retire_undone(repositories, actor, PaidLoad::Named(load), &mut changes).await?;
    period_lock::commit(repositories, changes).await?;
    Ok(title_id)
}
