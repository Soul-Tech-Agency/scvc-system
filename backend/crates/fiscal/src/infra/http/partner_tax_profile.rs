use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FiscalState;
use crate::application::usecases::partner_tax_profile::PartnerProfile;
use crate::application::usecases::partner_tax_profile::get::GetPartnerTaxProfileRequest;
use crate::application::usecases::partner_tax_profile::list::ListPartnerTaxProfilesRequest;
use crate::application::usecases::partner_tax_profile::update::UpdatePartnerTaxProfileRequest;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePartnerTaxProfileBody {
    #[schema(required = true, nullable = true)]
    profile_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerTaxProfileData {
    partner_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    partner_name: Option<String>,
    #[schema(required = true, example = "52998224725")]
    partner_document: Option<String>,
    #[schema(required = true, example = "9012345678")]
    state_registration: Option<String>,
    #[schema(required = true)]
    profile_id: Option<Uuid>,
    #[schema(required = true, example = "Produtor rural")]
    profile_name: Option<String>,
    #[schema(example = "derived")]
    source: String,
    #[schema(required = true)]
    derived_profile_id: Option<Uuid>,
    #[schema(required = true, example = "Produtor rural")]
    derived_profile_name: Option<String>,
}

impl From<&PartnerProfile> for PartnerTaxProfileData {
    fn from(row: &PartnerProfile) -> Self {
        Self {
            partner_id: row.partner_id,
            partner_name: row.partner.as_ref().map(|partner| partner.name.clone()),
            partner_document: row
                .partner
                .as_ref()
                .and_then(|partner| partner.document.as_ref())
                .map(|document| document.as_str().to_string()),
            state_registration: row
                .partner
                .as_ref()
                .and_then(|partner| partner.state_registration.clone()),
            profile_id: row.profile.as_ref().map(|profile| profile.id()),
            profile_name: row
                .profile
                .as_ref()
                .map(|profile| profile.name().to_string()),
            source: row.source.as_str().to_string(),
            derived_profile_id: row.derived.as_ref().map(|profile| profile.id()),
            derived_profile_name: row
                .derived
                .as_ref()
                .map(|profile| profile.name().to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerTaxProfileBody {
    data: PartnerTaxProfileData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerTaxProfileListBody {
    data: Vec<PartnerTaxProfileData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartnerTaxProfileListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    profile_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/partner-tax-profiles",
    operation_id = "fiscal_partner_tax_profile_list",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(PartnerTaxProfileListQuery),
    responses(
        (status = 200, description = "The partners with a profile set (`source` `set`), ordered by partner id, each with his name, document, and state registration from party (`null` when party no longer finds him) and the profile he would derive; filter: `profile_id`. A partner without one set has his derived profile in `GET /partner-tax-profiles/{partner_id}`", body = PartnerTaxProfileListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_tax_profile:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 502, description = "party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FiscalState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PartnerTaxProfileListQuery>,
) -> Result<Json<PartnerTaxProfileListBody>, UseCaseError> {
    let response = usecases
        .list_partner_tax_profiles
        .handle(
            &actor,
            ListPartnerTaxProfilesRequest {
                page: query.page,
                per_page: query.per_page,
                profile_id: query.profile_id,
            },
        )
        .await?;
    Ok(Json(PartnerTaxProfileListBody {
        data: response
            .data
            .iter()
            .map(PartnerTaxProfileData::from)
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/partner-tax-profiles/{partner_id}",
    operation_id = "fiscal_partner_tax_profile_get",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("partner_id" = Uuid, Path, description = "The party partner's id")),
    responses(
        (status = 200, description = "The partner's profile: the one set (`source` `set`), or the one derived from his document and state registration (`derived`); `profile_id` is `null` when his state registration is neither numeric nor ISENTO", body = PartnerTaxProfileBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_tax_profile:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 502, description = "party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(partner_id): ApiPath<Uuid>,
) -> Result<Json<PartnerTaxProfileBody>, UseCaseError> {
    let response = usecases
        .get_partner_tax_profile
        .handle(&actor, GetPartnerTaxProfileRequest { partner_id })
        .await?;
    Ok(Json(PartnerTaxProfileBody {
        data: PartnerTaxProfileData::from(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/partner-tax-profiles/{partner_id}",
    operation_id = "fiscal_partner_tax_profile_update",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("partner_id" = Uuid, Path, description = "The party partner's id")),
    request_body(
        content = UpdatePartnerTaxProfileBody,
        description = "`profile_id` sets the partner's profile; `null` clears it, back to the derived one"
    ),
    responses(
        (status = 200, description = "The partner's profile after the change", body = PartnerTaxProfileBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_tax_profile:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company, or no such profile not removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The profile was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 502, description = "party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(partner_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePartnerTaxProfileBody>,
) -> Result<Json<PartnerTaxProfileBody>, UseCaseError> {
    let response = usecases
        .update_partner_tax_profile
        .handle(
            &actor,
            UpdatePartnerTaxProfileRequest {
                partner_id,
                profile_id: body.profile_id,
            },
        )
        .await?;
    Ok(Json(PartnerTaxProfileBody {
        data: PartnerTaxProfileData::from(&response.data),
    }))
}
