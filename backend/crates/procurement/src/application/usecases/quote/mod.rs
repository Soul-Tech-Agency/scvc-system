pub mod register;
pub mod remove;
pub mod store_names;
pub mod update;

use shared_kernel::Actor;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::{personal_fields, request_json};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub fn quote_action(
    actor: &Actor,
    usecase: &str,
    quote_id: Uuid,
    before: &PurchaseRequest,
    after: &PurchaseRequest,
) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        &format!("procurement.quote.{usecase}"),
        "quote",
        quote_id,
    )
    .before(request_json(before))
    .after(request_json(after))
    .personal_fields(personal_fields(&[before, after]))
}
