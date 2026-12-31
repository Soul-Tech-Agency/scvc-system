use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::residue_setting::ResidueSettingView;
use crate::application::usecases::residue_setting::get::{
    GetResidueSettingsRequest, GetResidueSettingsUseCase,
};
use crate::application::usecases::residue_setting::report::ResidueReportUseCase;
use crate::application::usecases::residue_setting::update::{
    ResidueSettingItem, UpdateResidueSettingsRequest, UpdateResidueSettingsUseCase,
};

pub struct ResidueSettingUseCases {
    pub get: GetResidueSettingsUseCase,
    pub update: UpdateResidueSettingsUseCase,
    pub report: ResidueReportUseCase,
}

type ResidueSettingState = State<Arc<ResidueSettingUseCases>>;

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResidueSettingItemBody {
    grain_product_id: Uuid,
    #[schema(required = true)]
    residue_product_id: Option<Uuid>,
    #[schema(required = true)]
    expected_residue_product_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResidueSettingData {
    grain_product_id: Uuid,
    #[schema(example = "Milho")]
    grain_product_name: String,
    #[schema(required = true)]
    residue_product_id: Option<Uuid>,
    #[schema(required = true, example = "Resíduo de Milho")]
    residue_product_name: Option<String>,
}

impl From<&ResidueSettingView> for ResidueSettingData {
    fn from(view: &ResidueSettingView) -> Self {
        Self {
            grain_product_id: view.grain.id(),
            grain_product_name: view.grain.name().to_string(),
            residue_product_id: view.residue.as_ref().map(|residue| residue.id()),
            residue_product_name: view
                .residue
                .as_ref()
                .map(|residue| residue.name().to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResidueSettingListBody {
    data: Vec<ResidueSettingData>,
}

fn body(views: &[ResidueSettingView]) -> Json<ResidueSettingListBody> {
    Json(ResidueSettingListBody {
        data: views.iter().map(ResidueSettingData::from).collect(),
    })
}

#[utoipa::path(
    get,
    path = "/residue-settings",
    operation_id = "inventory_residue_settings_get",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "Each grain product of the company (not removed), by name, with the product its cleaning residue enters (`null` when none). Grain merchants only", body = ResidueSettingListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `product:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The active company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): ResidueSettingState,
    actor: Actor,
) -> Result<Json<ResidueSettingListBody>, UseCaseError> {
    let response = usecases
        .get
        .handle(&actor, GetResidueSettingsRequest)
        .await?;
    Ok(body(&response.data))
}

#[utoipa::path(
    put,
    path = "/residue-settings",
    operation_id = "inventory_residue_settings_put",
    tag = "inventory",
    security(("session" = [])),
    request_body(
        content = Vec<ResidueSettingItemBody>,
        description = "1 to 100 grains, each once: the residue product to set (`null` clears it) and, for the compare-and-set, the residue product the screen showed. Only existing products of the company: nothing is created, and no stock moves"
    ),
    responses(
        (status = 200, description = "Every grain's setting after the change, all rows applied or none; a row with the same value changes nothing", body = ResidueSettingListBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the company's owner, in person, configures the residue products: a member, an integration key or an assistant connection gets `forbidden`", body = ErrorBody),
        (status = 404, description = "A product that is not in the company or was removed (`not_found`, with `index`), or the active company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A grain's setting is no longer the expected one, or a product changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The residue product is not in kilograms (`product_not_in_kilograms`), or `invalid`: the grain is not a grain product, the residue product is a grain product or the grain itself, a repeated grain, or not 1 to 100 rows (with `field`, and `index` for a row)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): ResidueSettingState,
    actor: Actor,
    ApiJson(items): ApiJson<Vec<ResidueSettingItemBody>>,
) -> Result<Json<ResidueSettingListBody>, UseCaseError> {
    let response = usecases
        .update
        .handle(
            &actor,
            UpdateResidueSettingsRequest {
                items: items
                    .into_iter()
                    .map(|item| ResidueSettingItem {
                        grain_product_id: item.grain_product_id,
                        residue_product_id: item.residue_product_id,
                        expected_residue_product_id: item.expected_residue_product_id,
                    })
                    .collect(),
            },
        )
        .await?;
    Ok(body(&response.data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_needs_both_ids_and_refuses_unknown_fields() {
        let grain = Uuid::now_v7();
        assert!(
            serde_json::from_value::<ResidueSettingItemBody>(serde_json::json!({
                "grain_product_id": grain, "residue_product_id": null, "expected_residue_product_id": null
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<ResidueSettingItemBody>(serde_json::json!({
                "grain_product_id": grain, "residue_product_id": null, "expected_residue_product_id": null, "version": 1
            }))
            .is_err()
        );
    }
}
