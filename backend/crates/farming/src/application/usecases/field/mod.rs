pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::field::Field;

fn field_state(field: &Field) -> Value {
    json!({
        "property_id": field.property_id(),
        "name": field.name(),
        "area_m2": field.area_m2(),
        "deleted_at": field.deleted_at(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "field_name_in_use",
        message: "Já existe um talhão com este nome nesta propriedade.".to_string(),
    }
}

async fn require_active_property(
    properties: &dyn PropertyRepository,
    company_id: Uuid,
    property_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let Some(property_id) = property_id else {
        return Ok(());
    };
    properties
        .find(company_id, property_id)
        .await?
        .filter(|property| !property.is_removed())
        .map(|_| ())
        .ok_or(UseCaseError::NotFound("property"))
}
