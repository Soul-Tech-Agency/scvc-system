pub mod get;
pub mod list;
pub mod received_tickets;
pub mod update;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::AliasLabels;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::discount_alias::DiscountAlias;

fn alias_json(alias: &DiscountAlias) -> Value {
    json!({
        "id": alias.id(),
        "company_id": alias.company_id(),
        "scale_id": alias.scale_id(),
        "external_id": alias.external_id(),
        "name": alias.name(),
        "moisture": alias.moisture(),
        "impurity": alias.impurity(),
        "created_at": alias.created_at(),
    })
}

async fn labels(
    scales: &dyn ScaleRepository,
    company_id: Uuid,
    aliases: &[&DiscountAlias],
) -> Result<AliasLabels, UseCaseError> {
    AliasLabels::load(
        scales,
        company_id,
        aliases.iter().map(|alias| alias.scale_id()).collect(),
        HashMap::new(),
    )
    .await
}
