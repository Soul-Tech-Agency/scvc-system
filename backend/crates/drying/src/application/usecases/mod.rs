pub mod company_data;
pub mod cost_item;
pub mod dryer;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod reading;
pub mod report;
pub mod shift;
pub mod silo;

use std::collections::HashMap;

use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::FinanceDirectory;

fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

async fn category_names(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, UseCaseError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(finance
        .categories(company_id, ids)
        .await?
        .into_iter()
        .map(|category| (category.id, category.name))
        .collect())
}
