//! The names of cards that aren't the company's (ADR 0053 D9): only for what it will not pay back.
pub mod list;
pub mod register;
pub mod remove;
#[cfg(test)]
mod tests;
pub mod update;

use serde_json::json;
use shared_kernel::{RepositoryError, UseCaseError};

use crate::application::repositories::traits::paid_by_other_repository::LABEL_NAME_KEY;
use crate::application::usecases::conflict;
use crate::enterprise::entities::person_card_label::PersonCardLabel;

pub const PERSONAL_FIELDS: [&str; 1] = ["/name"];

pub fn label_json(label: &PersonCardLabel) -> serde_json::Value {
    json!({
        "id": label.id(),
        "company_id": label.company_id(),
        "name": label.name(),
        "created_at": label.created_at(),
        "deleted_at": label.deleted_at(),
    })
}

fn name_in_use(error: RepositoryError) -> UseCaseError {
    match &error {
        RepositoryError::Conflict(code) if code == LABEL_NAME_KEY => conflict(
            "card_label_name_in_use",
            "Já existe um cartão de outra pessoa com este nome nesta companhia.",
        ),
        _ => error.into(),
    }
}
