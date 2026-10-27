use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PartyState;
use crate::application::repositories::traits::company_link_repository::CompanyLinkView;
use crate::application::usecases::company_link::list::ListCompanyLinksRequest;
use crate::application::usecases::company_link::register::RegisterCompanyLinkRequest;
use crate::application::usecases::company_link::remove::RemoveCompanyLinkRequest;
use crate::application::usecases::company_link::shows_partner;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterCompanyLinkBody {
    farm_company_id: Uuid,
    partner_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyLinkSideData {
    id: Uuid,
    #[schema(example = "Fazenda Boa Vista")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyLinkData {
    id: Uuid,
    farm: CompanyLinkSideData,
    grain_merchant: CompanyLinkSideData,
    #[schema(required = true)]
    partner: Option<CompanyLinkSideData>,
    partner_removed: bool,
    created_at: DateTime<Utc>,
}

impl CompanyLinkData {
    fn of(view: &CompanyLinkView, actor: &Actor) -> Self {
        let link = &view.link;
        Self {
            id: link.id(),
            farm: CompanyLinkSideData {
                id: link.farm_company_id(),
                name: view.farm_name.clone(),
            },
            grain_merchant: CompanyLinkSideData {
                id: link.grain_merchant_company_id(),
                name: view.grain_merchant_name.clone(),
            },
            partner: shows_partner(actor, link).then(|| CompanyLinkSideData {
                id: link.partner_id(),
                name: view.partner_name.clone(),
            }),
            partner_removed: view.partner_removed,
            created_at: link.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyLinkBody {
    data: CompanyLinkData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyLinkListBody {
    data: Vec<CompanyLinkData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CompanyLinkListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/company-links",
    operation_id = "party_company_link_register",
    tag = "party",
    security(("session" = [])),
    request_body = RegisterCompanyLinkBody,
    responses(
        (status = 201, description = "The link between the farm and the active company (the cerealista)", body = CompanyLinkBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner of the cerealista, not a member of the farm (or no such farm), or not a user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the cerealista, or it is removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The farm is already linked to this cerealista (`company_link_exists`)", body = ErrorBody),
        (status = 422, description = "Not a farm and a cerealista (`invalid_company_kind`), or the partner's document is not the farm's (`link_partner_not_company`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterCompanyLinkBody>,
) -> Result<(StatusCode, Json<CompanyLinkBody>), UseCaseError> {
    let response = usecases
        .register_company_link
        .handle(
            &actor,
            RegisterCompanyLinkRequest {
                farm_company_id: body.farm_company_id,
                partner_id: body.partner_id,
            },
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(CompanyLinkBody {
            data: CompanyLinkData::of(&response.data, &actor),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/company-links",
    operation_id = "party_company_link_list",
    tag = "party",
    security(("session" = [])),
    params(
        CompanyLinkListQuery,
    ),
    responses(
        (status = 200, description = "The links where the active company is the farm or the cerealista, newest first; `partner` is `null` on the farm's side and for a member without `partner:read`", body = CompanyLinkListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a user, such as an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PartyState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CompanyLinkListQuery>,
) -> Result<Json<CompanyLinkListBody>, UseCaseError> {
    let response = usecases
        .list_company_links
        .handle(
            &actor,
            ListCompanyLinksRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(CompanyLinkListBody {
        data: response
            .data
            .iter()
            .map(|view| CompanyLinkData::of(view, &actor))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    delete,
    path = "/company-links/{id}",
    operation_id = "party_company_link_remove",
    tag = "party",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The link's id"),
    ),
    responses(
        (status = 200, description = "The link, deleted", body = CompanyLinkBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner of the farm or the cerealista removes (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such link with the active company on either side (`not_found`)", body = ErrorBody),
        (status = 409, description = "The link was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CompanyLinkBody>, UseCaseError> {
    let response = usecases
        .remove_company_link
        .handle(&actor, RemoveCompanyLinkRequest { id })
        .await?;
    Ok(Json(CompanyLinkBody {
        data: CompanyLinkData::of(&response.data, &actor),
    }))
}
