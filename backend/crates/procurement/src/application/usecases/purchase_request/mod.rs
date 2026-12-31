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

use shared_kernel::Actor;
use shared_kernel::events::ActionPerformed;

use super::{personal_fields, request_json};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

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
