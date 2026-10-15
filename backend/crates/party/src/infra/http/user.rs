use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::PartyState;
use crate::application::usecases::user::get::GetUserRequest;
use crate::application::usecases::user::purge::PurgeUserRequest;
use crate::application::usecases::user::register::RegisterUserRequest;
use crate::application::usecases::user::remove::RemoveUserRequest;
use crate::application::usecases::user::update::UpdateUserRequest;
use crate::enterprise::entities::user::User;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterUserBody {
    #[schema(example = "Ana Souza")]
    name: String,
    #[schema(example = "ana@example.com")]
    email: String,
    #[schema(example = "(14) 99999-9999")]
    phone: String,
    #[schema(example = "529.982.247-25")]
    document: String,
    confirmation_channel: Channel,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateUserBody {
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UserData {
    id: Uuid,
    name: String,
    #[schema(example = "ana@example.com")]
    email: String,
    #[schema(example = "+5514999999999")]
    phone: String,
    #[schema(example = "52998224725")]
    document: String,
    #[schema(required = true)]
    confirmed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UserBody {
    data: UserData,
}

impl From<&User> for UserBody {
    fn from(user: &User) -> Self {
        Self {
            data: UserData {
                id: user.id(),
                name: user.name().to_string(),
                email: user.email().as_str().to_string(),
                phone: user.phone().as_str().to_string(),
                document: user.document().as_str().to_string(),
                confirmed_at: user.confirmed_at(),
                created_at: user.created_at(),
                deleted_at: user.deleted_at(),
            },
        }
    }
}

#[utoipa::path(
    post,
    path = "/users",
    tag = "party",
    request_body = RegisterUserBody,
    responses(
        (status = 201, description = "The user was registered, unconfirmed; the sign-up code goes to the confirmation channel", body = UserBody),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "A `session` cookie or a key that does not authenticate (`unauthenticated`); a stale cookie is also cleared", body = ErrorBody),
        (status = 403, description = "Sent with the `session` cookie from an `Origin` that is not allowed (`forbidden`)", body = ErrorBody),
        (status = 409, description = "The e-mail (`email_in_use`), the phone (`phone_in_use`), or the document (`document_in_use`) belongs to another user", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(body): ApiJson<RegisterUserBody>,
) -> Result<(StatusCode, Json<UserBody>), UseCaseError> {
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

    Ok((StatusCode::CREATED, Json(UserBody::from(&response.data))))
}

#[utoipa::path(
    get,
    path = "/me",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The logged-in user", body = UserBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The user no longer exists (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PartyState,
    caller: Caller,
) -> Result<Json<UserBody>, UseCaseError> {
    let response = usecases.get_user.handle(&caller, GetUserRequest).await?;
    Ok(Json(UserBody::from(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/me",
    tag = "party",
    security(("session" = [])),
    request_body = UpdateUserBody,
    responses(
        (status = 200, description = "The user with the new name; the e-mail and the phone change only through a contact change", body = UserBody),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The user no longer exists (`not_found`)", body = ErrorBody),
        (status = 409, description = "The user was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(body): ApiJson<UpdateUserBody>,
) -> Result<Json<UserBody>, UseCaseError> {
    let response = usecases
        .update_user
        .handle(&caller, UpdateUserRequest { name: body.name })
        .await?;
    Ok(Json(UserBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/me",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The user, removed, with their memberships", body = UserBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The user no longer exists (`not_found`)", body = ErrorBody),
        (status = 409, description = "A company of the user was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The user is the only owner of a company (`last_owner`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    caller: Caller,
) -> Result<Json<UserBody>, UseCaseError> {
    let response = usecases
        .remove_user
        .handle(&caller, RemoveUserRequest)
        .await?;
    Ok(Json(UserBody::from(&response.data)))
}

#[utoipa::path(
    post,
    path = "/me/purge",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The user as it was before being deleted with their memberships, for good", body = UserBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The user no longer exists (`not_found`)", body = ErrorBody),
        (status = 409, description = "A company of the user was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The user is the only owner of a company (`last_owner`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): PartyState,
    caller: Caller,
) -> Result<Json<UserBody>, UseCaseError> {
    let response = usecases
        .purge_user
        .handle(&caller, PurgeUserRequest)
        .await?;
    Ok(Json(UserBody::from(&response.data)))
}
