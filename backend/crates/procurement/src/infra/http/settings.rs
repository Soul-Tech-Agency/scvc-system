use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;

use super::common::{ProcurementState, present};
use crate::application::usecases::settings::get::{GetSettingsRequest, GetSettingsUseCase};
use crate::application::usecases::settings::update::{
    UpdateSettingsRequest, UpdateSettingsUseCase,
};
use crate::enterprise::entities::settings::Settings;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProcurementSettingsBody {
    approval_required: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>, example = 50_000)]
    approval_from: Option<Option<i64>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProcurementSettingsData {
    approval_required: bool,
    #[schema(example = 50_000)]
    approval_from: Option<i64>,
}

impl From<&Settings> for ProcurementSettingsData {
    fn from(settings: &Settings) -> Self {
        Self {
            approval_required: settings.approval_required(),
            approval_from: settings.approval_from(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProcurementSettingsBody {
    data: ProcurementSettingsData,
}

#[utoipa::path(
    get,
    path = "/procurement/settings",
    operation_id = "procurement_settings_get",
    tag = "procurement",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The company's purchase settings, or the default (`approval_required` false, `approval_from` null) while the owner never changed them", body = ProcurementSettingsBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of the company (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(procurement): ProcurementState,
    actor: Actor,
) -> Result<Json<ProcurementSettingsBody>, UseCaseError> {
    let response = GetSettingsUseCase::new(procurement.repositories.clone())
        .handle(&actor, GetSettingsRequest)
        .await?;
    Ok(Json(ProcurementSettingsBody {
        data: ProcurementSettingsData::from(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/procurement/settings",
    operation_id = "procurement_settings_update",
    tag = "procurement",
    security(("session" = [])),
    request_body(
        content = UpdateProcurementSettingsBody,
        description = "`approval_required`: while true, a request is approved before it is bought. `approval_from`: with it, only purchases from that total in cents on, inclusive, need the approval; null clears it, and then every purchase needs it. A field left out keeps its value. Requests already awaiting approval or approved keep their status when either changes"
    ),
    responses(
        (status = 200, description = "The settings with the change", body = ProcurementSettingsBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `approval_from` not above zero, or above the largest value accepted)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiJson(body): ApiJson<UpdateProcurementSettingsBody>,
) -> Result<Json<ProcurementSettingsBody>, UseCaseError> {
    let response = UpdateSettingsUseCase::new(procurement.repositories.clone())
        .handle(
            &actor,
            UpdateSettingsRequest {
                approval_required: body.approval_required,
                approval_from: body.approval_from,
            },
        )
        .await?;
    Ok(Json(ProcurementSettingsBody {
        data: ProcurementSettingsData::from(&response.data),
    }))
}
