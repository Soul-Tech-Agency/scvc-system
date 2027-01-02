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
use crate::application::usecases::user::request_contact_change::{
    NewContact, RequestContactChangeRequest,
};
use crate::application::usecases::user::update::UpdateUserRequest;
use crate::enterprise::entities::contact_change::ContactChange;
use crate::enterprise::entities::user::User;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterUserBody {
    #[schema(example = "Ana Souza")]
    name: String,
    #[schema(example = "ana@example.com")]
    email: Option<String>,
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
    #[schema(example = "ana@example.com", required = true)]
    email: Option<String>,
    email_proven: bool,
    #[schema(example = "+5514999999999")]
    phone: String,
    phone_proven: bool,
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
                email: user.email().map(|email| email.as_str().to_string()),
                email_proven: user.email_proven_at().is_some(),
                phone: user.phone().as_str().to_string(),
                phone_proven: user.phone_proven_at().is_some(),
                document: user.document().as_str().to_string(),
                confirmed_at: user.confirmed_at(),
                created_at: user.created_at(),
                deleted_at: user.deleted_at(),
            },
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewEmailBody {
    #[schema(example = "nova@example.com")]
    email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPhoneBody {
    #[schema(example = "(14) 97777-6666")]
    phone: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum RequestContactChangeBody {
    Email(NewEmailBody),
    Phone(NewPhoneBody),
}

impl From<RequestContactChangeBody> for NewContact {
    fn from(body: RequestContactChangeBody) -> Self {
        match body {
            RequestContactChangeBody::Email(body) => NewContact::Email(body.email),
            RequestContactChangeBody::Phone(body) => NewContact::Phone(body.phone),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContactChangeData {
    id: Uuid,
    channel: Channel,
    #[schema(example = "nova@example.com")]
    destination: String,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContactChangeBody {
    data: ContactChangeData,
}

impl From<&ContactChange> for ContactChangeBody {
    fn from(change: &ContactChange) -> Self {
        Self {
            data: ContactChangeData {
                id: change.id(),
                channel: change.channel(),
                destination: change.destination().to_string(),
                created_at: change.created_at(),
            },
        }
    }
}

#[utoipa::path(
    post,
    path = "/users",
    operation_id = "party_user_register",
    tag = "party",
    request_body = RegisterUserBody,
    responses(
        (status = 201, description = "The user was registered, unconfirmed; the sign-up code goes to the confirmation channel", body = UserBody),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "A `session` cookie or a key that does not authenticate (`unauthenticated`); a stale cookie is also cleared", body = ErrorBody),
        (status = 403, description = "Sent with the `session` cookie from an `Origin` that is not allowed (`forbidden`)", body = ErrorBody),
        (status = 409, description = "The e-mail (`email_in_use`) or the document (`document_in_use`) belongs to another user, or another user proved the phone or waits to confirm it by WhatsApp (`phone_in_use`); a document held only by unconfirmed users is a claim, registered beside them", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`); a claim asking for its code by e-mail is `invalid` on `confirmation_channel`", body = ErrorBody),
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
    operation_id = "party_user_get",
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
    operation_id = "party_user_update",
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
    operation_id = "party_user_remove",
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
    operation_id = "party_user_purge",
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

#[utoipa::path(
    post,
    path = "/me/contact-changes",
    operation_id = "party_user_request_contact_change",
    tag = "party",
    security(("session" = [])),
    request_body(
        content = RequestContactChangeBody,
        description = "Exactly one of `email` or `phone`: the new contact. The code goes to it, by e-mail to an e-mail and by WhatsApp to a phone. The user's current e-mail or phone while unproven (`email_proven` or `phone_proven` false) is accepted, to prove it"
    ),
    responses(
        (status = 202, description = "The pending change. The user's e-mail or phone changes only after the code sent to the new contact is confirmed (`POST /auth/contact-changes`); a new request replaces the pending one of the same channel and its code. Above 1 code per minute or 5 per hour for the same contact, or 100 of these codes in 24 hours in the whole system, the answer is the same but no code is sent", body = ContactChangeBody),
        (status = 400, description = "Malformed request, neither or both of `email` and `phone`, or an unknown field (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The user no longer exists (`not_found`)", body = ErrorBody),
        (status = 422, description = "Not a valid e-mail or phone (`invalid`, with `field` `email` or `phone`), the user's current proven phone or proven e-mail (`contact_unchanged`), or the e-mail of another user or a phone another user proved (`contact_in_use`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`); this route shares the budget of `/auth/*` and `POST /users`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn request_contact_change(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(body): ApiJson<RequestContactChangeBody>,
) -> Result<(StatusCode, Json<ContactChangeBody>), UseCaseError> {
    let response = usecases
        .request_contact_change
        .handle(
            &caller,
            RequestContactChangeRequest {
                contact: body.into(),
            },
        )
        .await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(ContactChangeBody::from(&response.data)),
    ))
}
