use std::sync::Arc;

use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Caller, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::UseCases;
use crate::application::usecases::login_code::confirm_user_purge::ConfirmUserPurgeRequest;

#[derive(Deserialize, ToSchema)]
pub(crate) struct ConfirmUserPurgeBody {
    pub purge_request_id: Uuid,
    pub code: String,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UserPurgeConfirmationData {
    pub purge_request_id: Uuid,
    pub confirmed_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UserPurgeConfirmationResponse {
    pub data: UserPurgeConfirmationData,
}

#[utoipa::path(
    post,
    path = "/auth/user-purge-confirmations",
    tag = "auth",
    request_body = ConfirmUserPurgeBody,
    responses(
        (status = 200, description = "Código confirmado; a conta será apagada em 24 horas", body = UserPurgeConfirmationResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 422, description = "`invalid_code`: código errado, expirado ou de outro pedido", body = ErrorBody),
        (status = 429, description = "Muitas tentativas", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn confirm_user_purge(
    State(usecases): State<Arc<UseCases>>,
    caller: Caller,
    ApiJson(body): ApiJson<ConfirmUserPurgeBody>,
) -> Result<ApiJson<UserPurgeConfirmationResponse>, UseCaseError> {
    let response = usecases
        .confirm_user_purge
        .handle(
            &caller,
            ConfirmUserPurgeRequest {
                purge_request_id: body.purge_request_id,
                code: body.code,
            },
        )
        .await?;
    Ok(ApiJson(UserPurgeConfirmationResponse {
        data: UserPurgeConfirmationData {
            purge_request_id: body.purge_request_id,
            confirmed_at: response.data.used_at().unwrap_or_else(Utc::now),
        },
    }))
}
