pub mod approve;
pub mod buy;
pub mod cancel;
pub mod choose;
pub mod get;
pub mod list;
pub mod mark;
pub mod person_names;
pub mod record_expense;
pub mod register;
pub mod reject;
pub mod undo_buy;
pub mod undo_choice;
pub mod unmark;
pub mod update;

use shared_kernel::events::{ActionPerformed, EventEnvelope, PurchaseApprovalDecided};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Ports, personal_fields, request_json};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::value_objects::approval::ApprovalDecision;
use crate::enterprise::value_objects::choice::Choice;

pub fn change_action(
    actor: &Actor,
    usecase: &str,
    before: &PurchaseRequest,
    after: &PurchaseRequest,
) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        &format!("procurement.purchase_request.{usecase}"),
        "purchase_request",
        after.id(),
    )
    .before(request_json(before))
    .after(request_json(after))
    .personal_fields(personal_fields(&[before, after]))
}

pub async fn decision_notice(
    ports: &Ports,
    actor: &Actor,
    request: &PurchaseRequest,
    choice: &Choice,
    decision: ApprovalDecision,
    decided_by: Uuid,
) -> Result<Vec<EventEnvelope>, UseCaseError> {
    let Some(recipient_id) = choice
        .chosen_by()
        .filter(|chosen_by| *chosen_by != decided_by)
    else {
        return Ok(Vec::new());
    };
    let Some(company_name) = ports.companies.name(actor.company_id()).await? else {
        return Ok(Vec::new());
    };
    let note = request
        .approval()
        .and_then(|approval| approval.note())
        .map(str::to_string);
    Ok(vec![EventEnvelope::new(
        actor,
        &PurchaseApprovalDecided {
            company_id: actor.company_id(),
            company_name,
            purchase_request_id: request.id(),
            number: request.number().to_string(),
            item: request.item().to_string(),
            store_name: choice.store_name().to_string(),
            amount: choice.amount(),
            decision: decision.as_str().to_string(),
            note,
            decided_by,
            recipient_id,
        },
    )])
}
