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
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

/// Opens the bill again and gives the amount back to the advance. It works with the advances turned
/// off, so nothing that was done stays without a way back. Answers the bill's id.
pub async fn undo_deduction(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    mut offset: Offset,
    reason: &str,
    version: i64,
) -> Result<Uuid, UseCaseError> {
    let user_id = require_person(actor, "settlement:delete")?;
    let reason = NotChargedReason::parse_reversal(reason)?;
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
    let mut settlements = repositories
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
    for settlement in &mut settlements {
        check_reversal(repositories, ports, actor, &title, settlement).await?;
        title.unsettle(settlement.installment_number(), settlement.amount())?;
        settlement.remove(reason.as_str());
    }
    entry.reverse(user_id, reason.as_str());

    let mut people = repositories
        .contracts
        .people(company_id, &[line.advance.contract_id])
        .await?;
    people.extend(title.partner_id());
    people.sort_unstable();
    people.dedup();
    let action = ActionPerformed::new(
        actor,
        "finance.contract_advance.undo_deduction",
        "contract",
        line.advance.contract_id,
    )
    .after(json!({
        "advance_id": line.advance.id,
        "title": title_summary(&title),
        "offset": offset_summary(&offset),
        "amount": entry.amount,
        "reversal_reason": reason.as_str(),
    }))
    .personal_fields(["/title/description", "/reversal_reason"])
    .read_permission("title:read")
    .subject_ids(people);
    let mut changes = Changes::audited(action);
    changes
        .periods
        .push(PeriodTouch::month(company_id, offset.settled_on()));
    offset.reverse(user_id, reason, Utc::now());
    changes.titles.push(Stored::Changed(title));
    changes.offsets.push(Stored::Changed(offset));
    changes
        .settlements
        .extend(settlements.into_iter().map(Stored::Changed));
    changes.contract_advance_moves.push(Stored::Changed(entry));
    retire_undone(repositories, actor, PaidLoad::Named(None), &mut changes).await?;
    period_lock::commit(repositories, changes).await?;
    Ok(title_id)
}
