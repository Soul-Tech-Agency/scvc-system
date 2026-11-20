use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Caller, UseCaseError};
use utoipa::ToSchema;

use super::UseCases;
use crate::application::usecases::login_code::register::RegisterLoginCodeRequest;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterLoginCodeBody {
    pub contact: String,
}

#[utoipa::path(
    post,
    path = "/auth/codes",
    tag = "auth",
    request_body = RegisterLoginCodeBody,
    responses(
        (status = 202, description = "Pedido aceito; o código é enviado se o contato estiver cadastrado"),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 422, description = "E-mail ou telefone inválido", body = ErrorBody),
        (status = 429, description = "Muitas tentativas", body = ErrorBody),
    ),
    security(())
)]
pub(crate) async fn register_login_code(
    State(usecases): State<Arc<UseCases>>,
    caller: Caller,
    ApiJson(body): ApiJson<RegisterLoginCodeBody>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .register_login_code
        .handle(
            &caller,
            RegisterLoginCodeRequest {
                contact: body.contact,
            },
        )
        .await?;
    Ok(StatusCode::ACCEPTED)
}
