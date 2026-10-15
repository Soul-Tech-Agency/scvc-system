pub mod get;
pub mod list;

use std::collections::HashMap;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::AliasLabels;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::discount_alias::DiscountAlias;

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
