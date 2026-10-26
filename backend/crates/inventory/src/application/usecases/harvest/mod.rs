pub mod costs;
pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;
use shared_kernel::UseCaseError;

use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::enterprise::entities::harvest::Harvest;

const NAME_IN_USE: &str = "Já existe uma safra com este nome nesta companhia.";

fn harvest_json(harvest: &Harvest) -> serde_json::Value {
    json!({
        "id": harvest.id(),
        "company_id": harvest.company_id(),
        "name": harvest.name(),
        "crop": harvest.crop().as_str(),
        "season": harvest.season().map(|season| season.as_str()),
        "starts_on": harvest.starts_on(),
        "ends_on": harvest.ends_on(),
        "created_at": harvest.created_at(),
        "deleted_at": harvest.deleted_at(),
    })
}

async fn check_overlap(
    harvest_repository: &dyn HarvestRepository,
    harvest: &Harvest,
) -> Result<(), UseCaseError> {
    let same_crop = harvest_repository
        .of_crop(harvest.company_id(), harvest.crop())
        .await?;
    match same_crop.iter().find(|other| other.overlaps(harvest)) {
        Some(other) => Err(other.overlap_error().into()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::soybean_harvest;

    #[test]
    fn the_audited_harvest_has_its_crop_and_dates_as_stored() {
        let json = harvest_json(&soybean_harvest(Uuid::now_v7()));

        assert_eq!(json["crop"], "soybean");
        assert_eq!(json["starts_on"], "2025-09-01");
        assert_eq!(json["ends_on"], "2026-04-30");
    }
}
