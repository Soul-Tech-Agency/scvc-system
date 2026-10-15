use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;

use super::common::FinanceState;
use crate::application::usecases::settings::get::{GetSettingsRequest, GetSettingsUseCase};
use crate::application::usecases::settings::update::{
    UpdateSettingsRequest, UpdateSettingsUseCase,
};
use crate::enterprise::entities::settings::Settings;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSettingsBody {
    #[schema(example = 1_000)]
    withdrawal_markup_per_sack: Option<i64>,
    #[schema(example = 350)]
    drying_cleaning_fee_per_sack: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsData {
    #[schema(example = 1_000)]
    withdrawal_markup_per_sack: i64,
    #[schema(required = true, example = 350)]
    drying_cleaning_fee_per_sack: Option<i64>,
}

impl From<&Settings> for SettingsData {
    fn from(settings: &Settings) -> Self {
        Self {
            withdrawal_markup_per_sack: settings.withdrawal_markup_per_sack(),
            drying_cleaning_fee_per_sack: settings.drying_cleaning_fee_per_sack(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsBody {
    data: SettingsData,
}

#[utoipa::path(
    get,
    path = "/finance/settings",
    operation_id = "finance_settings_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The company's finance settings, or the defaults while nothing was set (a markup of R$ 10,00 and no drying and cleaning fee)", body = SettingsBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of the company (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<SettingsBody>, UseCaseError> {
    let response = GetSettingsUseCase::new(finance.repositories.clone())
        .handle(&actor, GetSettingsRequest)
        .await?;
    Ok(Json(SettingsBody {
        data: SettingsData::from(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/finance/settings",
    operation_id = "finance_settings_update",
    tag = "finance",
    security(("session" = [])),
    request_body(
        content = UpdateSettingsBody,
        description = "Only the values that change; setting the drying and cleaning fee values the withdrawals waiting for one and creates their receivables"
    ),
    responses(
        (status = 200, description = "The settings with the changes", body = SettingsBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner (`forbidden`)", body = ErrorBody),
        (status = 409, description = "A waiting withdrawal changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A negative value (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<UpdateSettingsBody>,
) -> Result<Json<SettingsBody>, UseCaseError> {
    let response = UpdateSettingsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdateSettingsRequest {
                withdrawal_markup_per_sack: body.withdrawal_markup_per_sack,
                drying_cleaning_fee_per_sack: body.drying_cleaning_fee_per_sack,
            },
        )
        .await?;
    Ok(Json(SettingsBody {
        data: SettingsData::from(&response.data),
    }))
}
