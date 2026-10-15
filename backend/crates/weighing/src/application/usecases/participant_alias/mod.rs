pub mod get;
pub mod list;
pub mod unlink_partner;
pub mod update;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{AliasLabels, unique};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::participant_alias::ParticipantAlias;

fn alias_json(alias: &ParticipantAlias) -> Value {
    json!({
        "id": alias.id(),
        "company_id": alias.company_id(),
        "scale_id": alias.scale_id(),
        "partner_type": alias.partner_type().as_str(),
        "external_id": alias.external_id(),
        "name": alias.name(),
        "partner_id": alias.partner_id(),
        "own_stock": alias.own_stock(),
        "created_at": alias.created_at(),
    })
}

async fn labels(
    scales: &dyn ScaleRepository,
    partners: &dyn PartnerDirectory,
    company_id: Uuid,
    aliases: &[&ParticipantAlias],
) -> Result<AliasLabels, UseCaseError> {
    let partner_ids = unique(aliases.iter().filter_map(|alias| alias.partner_id()));
    let names = if partner_ids.is_empty() {
        HashMap::new()
    } else {
        partners.names(company_id, &partner_ids).await?
    };
    AliasLabels::load(
        scales,
        company_id,
        aliases.iter().map(|alias| alias.scale_id()).collect(),
        names,
    )
    .await
}
