use std::fmt;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::Permission;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{AuthState, NO_STORE, PageQuery, REDACTED};
use crate::application::usecases::integration_key::get::GetIntegrationKeyRequest;
use crate::application::usecases::integration_key::list::ListIntegrationKeysRequest;
use crate::application::usecases::integration_key::register::RegisterIntegrationKeyRequest;
use crate::application::usecases::integration_key::remove::RemoveIntegrationKeyRequest;
use crate::application::usecases::integration_key::update::UpdateIntegrationKeyRequest;
use crate::enterprise::entities::integration_key::IntegrationKey;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterIntegrationKeyBody {
    #[schema(example = "Automação da balança")]
    name: String,
    #[schema(example = json!(["ticket:create", "ticket:read"]))]
    permissions: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateIntegrationKeyBody {
    name: Option<String>,
    #[schema(example = json!(["ticket:read"]))]
    permissions: Option<Vec<String>>,
    current_name: Option<String>,
    #[schema(example = json!(["ticket:read"]))]
    current_permissions: Option<Vec<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntegrationKeyData {
    id: Uuid,
    name: String,
    #[schema(example = "a1b2")]
    last_four: String,
    #[schema(example = json!(["ticket:create", "ticket:read"]))]
    permissions: Vec<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    revoked_at: Option<DateTime<Utc>>,
}

impl From<&IntegrationKey> for IntegrationKeyData {
    fn from(key: &IntegrationKey) -> Self {
        Self {
            id: key.id(),
            name: key.name().to_string(),
            last_four: key.last_four().to_string(),
            permissions: key
                .permissions()
                .iter()
                .map(|permission| Permission::as_str(permission).to_string())
                .collect(),
            created_by: key.created_by(),
            created_at: key.created_at(),
            revoked_at: key.revoked_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntegrationKeyBody {
    data: IntegrationKeyData,
}

impl From<&IntegrationKey> for IntegrationKeyBody {
    fn from(key: &IntegrationKey) -> Self {
        Self {
            data: IntegrationKeyData::from(key),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct NewIntegrationKeyBody {
    data: IntegrationKeyData,
    #[schema(
        example = "01960000-0000-7000-8000-000000000000.c2VjcmV0LW9mLTMyLWJ5dGVzLWluLWJhc2U2NHVybA"
    )]
    key: String,
}

impl fmt::Debug for NewIntegrationKeyBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NewIntegrationKeyBody")
            .field("data", &self.data)
            .field("key", &REDACTED)
            .finish()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntegrationKeyListBody {
    data: Vec<IntegrationKeyData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/integration-keys",
    operation_id = "auth_integration_key_register",
    tag = "auth",
    security(("session" = [])),
    request_body = RegisterIntegrationKeyBody,
    responses(
        (status = 201, description = "The key; `key` is the full key (`<id>.<secret>`), shown only this once", body = NewIntegrationKeyBody,
            headers(
                ("Cache-Control" = String, description = "`no-store`: the full key is never kept by a cache"),
                ("Pragma" = String, description = "`no-cache`")
            )),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `integration_key:create`, or a permission the member does not hold; or `ticket:create` given by who does not have `manual_ticket:manage`, whose `message` says why: a ticket sent by a key never waits for approval; or permissions that show each person's pay, given by who does not see it, whose `message` says why too (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another key of the company has this name (`integration_key_name_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), or the company already has 50 keys that aren't revoked (`integration_key_limit`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): AuthState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterIntegrationKeyBody>,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .register_integration_key
        .handle(
            &actor,
            RegisterIntegrationKeyRequest {
                name: body.name,
                permissions: body.permissions,
            },
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        NO_STORE,
        Json(NewIntegrationKeyBody {
            data: IntegrationKeyData::from(&response.data),
            key: response.key,
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/integration-keys",
    operation_id = "auth_integration_key_list",
    tag = "auth",
    security(("session" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "The company's keys not revoked, newest first; never the secret", body = IntegrationKeyListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `integration_key:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): AuthState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<IntegrationKeyListBody>, UseCaseError> {
    let response = usecases
        .list_integration_keys
        .handle(
            &actor,
            ListIntegrationKeysRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(IntegrationKeyListBody {
        data: response.data.iter().map(IntegrationKeyData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/integration-keys/{id}",
    operation_id = "auth_integration_key_get",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The key's id")),
    responses(
        (status = 200, description = "The key, never the secret", body = IntegrationKeyBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `integration_key:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such key in the company, or it was revoked (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): AuthState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<IntegrationKeyBody>, UseCaseError> {
    let response = usecases
        .get_integration_key
        .handle(&actor, GetIntegrationKeyRequest { id })
        .await?;
    Ok(Json(IntegrationKeyBody::from(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/integration-keys/{id}",
    operation_id = "auth_integration_key_update",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The key's id")),
    request_body(
        content = UpdateIntegrationKeyBody,
        description = "The fields that change and, optionally, the values the client read (`current_name`, `current_permissions`); the key itself never changes"
    ),
    responses(
        (status = 200, description = "The key with the changes", body = IntegrationKeyBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `integration_key:update`, or a permission of the key the member does not hold; or `ticket:create` added by who does not have `manual_ticket:manage`, with the `message` of the creation: a key that already had it can still be renamed and narrowed; or permissions that start to show each person's pay, left by who does not see it, whose `message` says why too (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such key in the company, or it was revoked (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another key of the company has this name (`integration_key_name_in_use`), the stored values are not `current_name` or `current_permissions`, or the key was changed or revoked at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): AuthState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateIntegrationKeyBody>,
) -> Result<Json<IntegrationKeyBody>, UseCaseError> {
    let response = usecases
        .update_integration_key
        .handle(
            &actor,
            UpdateIntegrationKeyRequest {
                id,
                name: body.name,
                permissions: body.permissions,
                current_name: body.current_name,
                current_permissions: body.current_permissions,
            },
        )
        .await?;
    Ok(Json(IntegrationKeyBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/integration-keys/{id}",
    operation_id = "auth_integration_key_remove",
    tag = "auth",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The key's id")),
    responses(
        (status = 200, description = "The key, revoked; it stops working at once", body = IntegrationKeyBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `integration_key:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such key in the company, or it was revoked (`not_found`)", body = ErrorBody),
        (status = 409, description = "The key was revoked at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): AuthState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<IntegrationKeyBody>, UseCaseError> {
    let response = usecases
        .remove_integration_key
        .handle(&actor, RemoveIntegrationKeyRequest { id })
        .await?;
    Ok(Json(IntegrationKeyBody::from(&response.data)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_body_rejects_an_unknown_field() {
        assert!(
            serde_json::from_value::<UpdateIntegrationKeyBody>(serde_json::json!({
                "name": "Balança",
                "secret": "x"
            }))
            .is_err()
        );
    }

    #[test]
    fn the_update_body_takes_only_what_changes() {
        let body: UpdateIntegrationKeyBody =
            serde_json::from_value(serde_json::json!({ "name": "Balança" })).unwrap();

        assert_eq!(body.name.as_deref(), Some("Balança"));
        assert!(body.permissions.is_none());
    }
    #[test]
    fn the_new_key_body_never_shows_the_key_in_debug() {
        let key = crate::application::usecases::fixtures::key(
            Uuid::now_v7(),
            "Balança",
            &["ticket:create"],
        );
        let full = format!("{}.c2VjcmV0LW9mLTMyLWJ5dGVz", key.id());
        let body = NewIntegrationKeyBody {
            data: IntegrationKeyData::from(&key),
            key: full.clone(),
        };

        let text = format!("{body:?}");

        assert!(!text.contains(&full), "{text}");
        assert!(!text.contains("c2VjcmV0LW9mLTMyLWJ5dGVz"), "{text}");
        assert!(text.contains("[redacted]"), "{text}");
    }
}
