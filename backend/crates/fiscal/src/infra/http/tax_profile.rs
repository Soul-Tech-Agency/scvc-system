use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FiscalState;
use crate::application::usecases::tax_profile::get::GetTaxProfileRequest;
use crate::application::usecases::tax_profile::list::ListTaxProfilesRequest;
use crate::application::usecases::tax_profile::register::RegisterTaxProfileRequest;
use crate::application::usecases::tax_profile::remove::RemoveTaxProfileRequest;
use crate::application::usecases::tax_profile::update::UpdateTaxProfileRequest;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

#[derive(Debug, Deserialize, ToSchema)]
pub struct TaxProfileNameBody {
    #[schema(example = "Cooperativa")]
    name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTaxProfileBody {
    #[schema(example = "Cooperativa")]
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxProfileData {
    id: Uuid,
    #[schema(example = "Produtor rural")]
    name: String,
    #[schema(required = true, example = "rural_producer")]
    system_key: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&CustomerTaxProfile> for TaxProfileData {
    fn from(profile: &CustomerTaxProfile) -> Self {
        Self {
            id: profile.id(),
            name: profile.name().to_string(),
            system_key: profile.system_key().map(|key| key.as_str().to_string()),
            created_at: profile.created_at(),
            deleted_at: profile.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxProfileBody {
    data: TaxProfileData,
}

impl From<&CustomerTaxProfile> for TaxProfileBody {
    fn from(profile: &CustomerTaxProfile) -> Self {
        Self {
            data: TaxProfileData::from(profile),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxProfileListBody {
    data: Vec<TaxProfileData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TaxProfileListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/tax-profiles",
    operation_id = "fiscal_tax_profile_register",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    request_body = TaxProfileNameBody,
    responses(
        (status = 201, description = "The new kind of customer, without a system key; it reaches a partner only when set on him", body = TaxProfileBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_profile:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another profile of the company has this name (`tax_profile_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid name (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body): ApiJson<TaxProfileNameBody>,
) -> Result<(StatusCode, Json<TaxProfileBody>), UseCaseError> {
    let response = usecases
        .register_tax_profile
        .handle(&actor, RegisterTaxProfileRequest { name: body.name })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(TaxProfileBody::from(&response.data)),
    ))
}

#[utoipa::path(
    get,
    path = "/tax-profiles",
    operation_id = "fiscal_tax_profile_list",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(TaxProfileListQuery),
    responses(
        (status = 200, description = "The company's profiles not removed, ordered by name, then id; the three system profiles are created the first time they are read", body = TaxProfileListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_profile:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FiscalState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TaxProfileListQuery>,
) -> Result<Json<TaxProfileListBody>, UseCaseError> {
    let response = usecases
        .list_tax_profiles
        .handle(
            &actor,
            ListTaxProfilesRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(TaxProfileListBody {
        data: response.data.iter().map(TaxProfileData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/tax-profiles/{id}",
    operation_id = "fiscal_tax_profile_get",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The profile's id")),
    responses(
        (status = 200, description = "The profile", body = TaxProfileBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_profile:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such profile in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaxProfileBody>, UseCaseError> {
    let response = usecases
        .get_tax_profile
        .handle(&actor, GetTaxProfileRequest { id })
        .await?;
    Ok(Json(TaxProfileBody::from(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/tax-profiles/{id}",
    operation_id = "fiscal_tax_profile_update",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The profile's id")),
    request_body(
        content = UpdateTaxProfileBody,
        description = "Only the name changes, system profiles included; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The profile with the changes", body = TaxProfileBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_profile:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such profile in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another profile has this name (`tax_profile_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid name (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateTaxProfileBody>,
) -> Result<Json<TaxProfileBody>, UseCaseError> {
    let response = usecases
        .update_tax_profile
        .handle(
            &actor,
            UpdateTaxProfileRequest {
                id,
                name: body.name,
            },
        )
        .await?;
    Ok(Json(TaxProfileBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/tax-profiles/{id}",
    operation_id = "fiscal_tax_profile_remove",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The profile's id")),
    responses(
        (status = 200, description = "The profile, removed", body = TaxProfileBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_profile:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such profile in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A rule or a partner started using it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A system profile (`system_tax_profile`), or one a rule or a partner uses (`tax_profile_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaxProfileBody>, UseCaseError> {
    let response = usecases
        .remove_tax_profile
        .handle(&actor, RemoveTaxProfileRequest { id })
        .await?;
    Ok(Json(TaxProfileBody::from(&response.data)))
}
