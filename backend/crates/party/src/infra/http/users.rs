use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::State as PartyState;
use crate::application::usecases::user::cancel_purge::CancelUserPurgeRequest;
use crate::application::usecases::user::get::GetUserRequest;
use crate::application::usecases::user::register::RegisterUserRequest;
use crate::application::usecases::user::remove::RemoveUserRequest;
use crate::application::usecases::user::request_purge::RequestUserPurgeRequest;
use crate::application::usecases::user::update::UpdateUserRequest;
use crate::enterprise::entities::{User, UserPurgeRequest};
use crate::enterprise::value_objects::UserPurgeStatus;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterUserBody {
    name: String,
    email: String,
    phone: String,
    document: String,
    confirmation_channel: Channel,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateUserBody {
    name: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UserData {
    id: Uuid,
    name: String,
    email: String,
    phone: String,
    document: String,
    confirmed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<User> for UserData {
    fn from(user: User) -> Self {
        Self {
            id: user.id(),
            name: user.name().to_string(),
            email: user.email().as_str().to_string(),
            phone: user.phone().as_str().to_string(),
            document: user.document().as_str().to_string(),
            confirmed_at: user.confirmed_at(),
            created_at: user.created_at(),
            deleted_at: user.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UserResponse {
    data: UserData,
}

impl UserResponse {
    fn of(user: User) -> ApiJson<Self> {
        ApiJson(Self { data: user.into() })
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RequestUserPurgeBody {
    channel: Channel,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UserPurgeStatusData {
    AwaitingCode,
    Scheduled,
    Canceled,
}

impl From<UserPurgeStatus> for UserPurgeStatusData {
    fn from(status: UserPurgeStatus) -> Self {
        match status {
            UserPurgeStatus::AwaitingCode => Self::AwaitingCode,
            UserPurgeStatus::Scheduled => Self::Scheduled,
            UserPurgeStatus::Canceled => Self::Canceled,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UserPurgeRequestData {
    id: Uuid,
    status: UserPurgeStatusData,
    channel: Channel,
    purge_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl From<UserPurgeRequest> for UserPurgeRequestData {
    fn from(request: UserPurgeRequest) -> Self {
        Self {
            id: request.id(),
            status: request.status().into(),
            channel: request.channel(),
            purge_at: request.purge_at(),
            created_at: request.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UserPurgeRequestResponse {
    data: UserPurgeRequestData,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MeData {
    #[serde(flatten)]
    user: UserData,
    purge_request: Option<UserPurgeRequestData>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MeResponse {
    data: MeData,
}

#[utoipa::path(
    post,
    path = "/users",
    tag = "party",
    request_body = RegisterUserBody,
    responses(
        (status = 201, description = "Conta criada, aguardando confirmação", body = UserResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `email_in_use`, `phone_in_use`, `document_in_use`", body = ErrorBody),
        (status = 429, description = "Muitas requisições", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(())
)]
pub(crate) async fn register(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(body): ApiJson<RegisterUserBody>,
) -> Result<(StatusCode, ApiJson<UserResponse>), UseCaseError> {
    let response = usecases
        .register_user
        .handle(
            &caller,
            RegisterUserRequest {
                name: body.name,
                email: body.email,
                phone: body.phone,
                document: body.document,
                confirmation_channel: body.confirmation_channel,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, UserResponse::of(response.data)))
}

#[utoipa::path(
    get,
    path = "/me",
    tag = "party",
    responses(
        (status = 200, description = "O usuário logado, com o pedido para apagar a conta quando agendado", body = MeResponse),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn get(
    State(usecases): PartyState,
    caller: Caller,
) -> Result<ApiJson<MeResponse>, UseCaseError> {
    let response = usecases.get_user.handle(&caller, GetUserRequest).await?;
    Ok(ApiJson(MeResponse {
        data: MeData {
            user: response.data.into(),
            purge_request: response.purge_request.map(Into::into),
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/me",
    tag = "party",
    request_body = UpdateUserBody,
    responses(
        (status = 200, description = "Usuário alterado", body = UserResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn update(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(body): ApiJson<UpdateUserBody>,
) -> Result<ApiJson<UserResponse>, UseCaseError> {
    let response = usecases
        .update_user
        .handle(&caller, UpdateUserRequest { name: body.name })
        .await?;
    Ok(UserResponse::of(response.data))
}

#[utoipa::path(
    delete,
    path = "/me",
    tag = "party",
    responses(
        (status = 200, description = "Conta removida", body = UserResponse),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "`sole_owner`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn remove(
    State(usecases): PartyState,
    caller: Caller,
) -> Result<ApiJson<UserResponse>, UseCaseError> {
    let response = usecases
        .remove_user
        .handle(&caller, RemoveUserRequest)
        .await?;
    Ok(UserResponse::of(response.data))
}

#[utoipa::path(
    post,
    path = "/me/purge",
    tag = "party",
    request_body = RequestUserPurgeBody,
    responses(
        (status = 202, description = "Pedido salvo; o código foi pedido e a conta só é apagada 24 horas depois de confirmado", body = UserPurgeRequestResponse),
        (status = 400, description = "Requisição inválida", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `sole_owner`, `purge_already_scheduled`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn request_purge(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(body): ApiJson<RequestUserPurgeBody>,
) -> Result<(StatusCode, ApiJson<UserPurgeRequestResponse>), UseCaseError> {
    let response = usecases
        .request_user_purge
        .handle(
            &caller,
            RequestUserPurgeRequest {
                channel: body.channel,
            },
        )
        .await?;
    Ok((
        StatusCode::ACCEPTED,
        ApiJson(UserPurgeRequestResponse {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/me/purge/cancel",
    tag = "party",
    responses(
        (status = 200, description = "Pedido cancelado", body = UserPurgeRequestResponse),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Nenhum pedido aguardando o código ou agendado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn cancel_purge(
    State(usecases): PartyState,
    caller: Caller,
) -> Result<ApiJson<UserPurgeRequestResponse>, UseCaseError> {
    let response = usecases
        .cancel_user_purge
        .handle(&caller, CancelUserPurgeRequest)
        .await?;
    Ok(ApiJson(UserPurgeRequestResponse {
        data: response.data.into(),
    }))
}
