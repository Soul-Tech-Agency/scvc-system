use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;

use super::{State as FinanceState, nullable};
use crate::application::usecases::settings::get::GetSettingsRequest;
use crate::application::usecases::settings::update::UpdateSettingsRequest;
use crate::enterprise::entities::Settings;

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateSettingsBody {
    withdrawal_markup_per_sack: Option<i64>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(nullable)]
    drying_cleaning_fee_per_sack: Option<Option<i64>>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SettingsData {
    withdrawal_markup_per_sack: i64,
    drying_cleaning_fee_per_sack: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SettingsResponse {
    data: SettingsData,
}

impl SettingsResponse {
    fn of(settings: &Settings) -> ApiJson<Self> {
        ApiJson(Self {
            data: SettingsData {
                withdrawal_markup_per_sack: settings.withdrawal_markup_per_sack(),
                drying_cleaning_fee_per_sack: settings.drying_cleaning_fee_per_sack(),
            },
        })
    }
}

#[utoipa::path(
    get, path = "/finance/settings", tag = "finance",
    responses(
        (status = 200, description = "As configurações financeiras da empresa", body = SettingsResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): FinanceState,
    actor: Actor,
) -> Result<ApiJson<SettingsResponse>, UseCaseError> {
    let response = usecases
        .get_settings
        .handle(&actor, GetSettingsRequest)
        .await?;
    Ok(SettingsResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/finance/settings", tag = "finance",
    request_body = UpdateSettingsBody,
    responses(
        (status = 200, description = "Configurações alteradas; com a taxa, as retiradas pendentes são valoradas", body = SettingsResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono", body = ErrorBody),
        (status = 409, description = "Uma retirada mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "Dados inválidos", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<UpdateSettingsBody>,
) -> Result<ApiJson<SettingsResponse>, UseCaseError> {
    let response = usecases
        .update_settings
        .handle(
            &actor,
            UpdateSettingsRequest {
                withdrawal_markup_per_sack: body.withdrawal_markup_per_sack,
                drying_cleaning_fee_per_sack: body.drying_cleaning_fee_per_sack,
            },
        )
        .await?;
    Ok(SettingsResponse::of(&response.data))
}
