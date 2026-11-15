pub mod list;
pub mod set;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, UseCaseError};

use crate::application::repositories::traits::provision_opening_repository::{
    OPENING_CHANGED, ProvisionOpeningRepository,
};
use crate::application::usecases::conflict;

use crate::enterprise::entities::provision_opening::ProvisionOpening;

pub fn opening_json(opening: &ProvisionOpening) -> Value {
    json!({
        "id": opening.id(),
        "employee_id": opening.employee_id(),
        "kind": opening.kind().as_str(),
        "as_of": opening.as_of().first_day(),
        "amount": opening.amount(),
        "document_id": opening.document_id(),
    })
}

pub async fn save(
    repository: &dyn ProvisionOpeningRepository,
    opening: &ProvisionOpening,
    action: &(dyn for<'x> Fn(Option<&'x ProvisionOpening>) -> ActionPerformed + Send + Sync),
) -> Result<(), UseCaseError> {
    repository
        .set(opening, action)
        .await
        .map_err(|error| match error {
            RepositoryError::Conflict(constraint) if constraint == OPENING_CHANGED => conflict(
                "opening_changed",
                "Outra pessoa mudou este saldo inicial agora. Atualize e tente de novo.",
            ),
            RepositoryError::Conflict(constraint)
                if constraint == "provision_openings_document_fkey" =>
            {
                UseCaseError::NotFound("document")
            }
            other => other.into(),
        })
}
