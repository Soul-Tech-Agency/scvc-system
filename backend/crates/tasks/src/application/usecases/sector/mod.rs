pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::value_objects::brasilia::today;

const PERSONAL_FIELDS: [&str; 1] = ["/what_to_look_at"];

fn sector_state(sector: &Sector) -> Value {
    json!({
        "area_id": sector.area_id(),
        "name": sector.name(),
        "caretakers": sector
            .caretakers()
            .iter()
            .map(|person| json!({"kind": person.kind(), "id": person.id()}))
            .collect::<Vec<_>>(),
        "what_to_look_at": sector.what_to_look_at(),
        "frequency_days": sector.frequency_days(),
        "deleted_at": sector.deleted_at(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "sector_name_in_use",
        message: "Já existe um setor com este nome.".to_string(),
    }
}

async fn labels_of(
    lookups: &Lookups,
    company_id: Uuid,
    sectors: &[Sector],
) -> Result<Labels, UseCaseError> {
    let mut needs = Needs::default();
    for sector in sectors {
        needs.sector(sector);
    }
    lookups.labels(company_id, &needs, today()).await
}
