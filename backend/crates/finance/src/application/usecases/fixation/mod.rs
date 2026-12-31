pub mod get;
pub mod list;
pub mod register;
pub mod remove;

use serde_json::json;
use shared_kernel::Actor;

use crate::application::usecases::LabelIds;
use crate::application::usecases::contract_advance::ask_advances;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixationView {
    pub fixation: Fixation,
    pub used_quantity: i64,
}

pub fn fixation_json(fixation: &Fixation) -> serde_json::Value {
    json!({
        "id": fixation.id(),
        "company_id": fixation.company_id(),
        "contract_id": fixation.contract_id(),
        "quantity": fixation.quantity(),
        "price_per_sack": fixation.price_per_sack(),
        "fixed_on": fixation.fixed_on(),
        "created_at": fixation.created_at(),
    })
}

pub fn label_ids<'a>(actor: &Actor, fixations: impl Iterator<Item = &'a Fixation>) -> LabelIds {
    let mut ids = LabelIds::default();
    for fixation in fixations {
        ids.contracts.push(fixation.contract_id());
        ids.titles.push(TitleOrigin::Fixation(fixation.id()));
    }
    ask_advances(actor, &mut ids);
    ids
}
