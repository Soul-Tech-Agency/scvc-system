use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{WeighingState, present};
use crate::application::usecases::AliasLabels;
use crate::application::usecases::participant_alias::get::GetParticipantAliasRequest;
use crate::application::usecases::participant_alias::list::ListParticipantAliasesRequest;
use crate::application::usecases::participant_alias::update::UpdateParticipantAliasRequest;
use crate::enterprise::entities::participant_alias::ParticipantAlias;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateParticipantAliasBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    partner_id: Option<Option<Uuid>>,
    own_stock: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ParticipantAliasData {
    id: Uuid,
    scale_id: Uuid,
    #[schema(required = true, example = "Balança da matriz")]
    scale_name: Option<String>,
    partner_type: PartnerType,
    #[schema(example = "15")]
    external_id: String,
    #[schema(required = true, example = "MAGNO ANTÔNIO")]
    name: Option<String>,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "Magno Antonio da Silva")]
    partner_name: Option<String>,
    own_stock: bool,
    created_at: DateTime<Utc>,
}

impl ParticipantAliasData {
    fn new(alias: &ParticipantAlias, labels: &AliasLabels) -> Self {
        Self {
            id: alias.id(),
            scale_id: alias.scale_id(),
            scale_name: labels.scale_name(alias.scale_id()).map(str::to_string),
            partner_type: alias.partner_type(),
            external_id: alias.external_id().to_string(),
            name: alias.name().map(str::to_string),
            partner_id: alias.partner_id(),
            partner_name: alias
                .partner_id()
                .and_then(|id| labels.link_name(id))
                .map(str::to_string),
            own_stock: alias.own_stock(),
            created_at: alias.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ParticipantAliasBody {
    data: ParticipantAliasData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ParticipantAliasListBody {
    data: Vec<ParticipantAliasData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ParticipantAliasListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    #[param(example = "producer")]
    partner_type: Option<String>,
    linked: Option<bool>,
    partner_id: Option<Uuid>,
    #[param(example = "magno antonio")]
    search: Option<String>,
}

#[utoipa::path(
    get,
    path = "/participant-aliases",
    operation_id = "weighing_participant_alias_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(ParticipantAliasListQuery),
    responses(
        (status = 200, description = "The company's participant codes, producers first, then newest first (`created_at`, then `id`). `linked=true` keeps the codes linked to a partner or to the company's own stock; `search` matches part of the name or of the scale code (`external_id`), without accents, capitals, or punctuation", body = ParticipantAliasListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `participant_alias:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, `partner_type`, or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ParticipantAliasListQuery>,
) -> Result<Json<ParticipantAliasListBody>, UseCaseError> {
    let response = usecases
        .list_participant_aliases
        .handle(
            &actor,
            ListParticipantAliasesRequest {
                page: query.page,
                per_page: query.per_page,
                scale_id: query.scale_id,
                partner_type: query.partner_type,
                linked: query.linked,
                partner_id: query.partner_id,
                search: query.search,
            },
        )
        .await?;
    Ok(Json(ParticipantAliasListBody {
        data: response
            .data
            .iter()
            .map(|alias| ParticipantAliasData::new(alias, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/participant-aliases/{id}",
    operation_id = "weighing_participant_alias_get",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The participant alias's id")),
    responses(
        (status = 200, description = "The participant code", body = ParticipantAliasBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `participant_alias:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such code in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ParticipantAliasBody>, UseCaseError> {
    let response = usecases
        .get_participant_alias
        .handle(&actor, GetParticipantAliasRequest { id })
        .await?;
    Ok(Json(ParticipantAliasBody {
        data: ParticipantAliasData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/participant-aliases/{id}",
    operation_id = "weighing_participant_alias_update",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The participant alias's id")),
    request_body(
        content = UpdateParticipantAliasBody,
        description = "`{ partner_id }` links the code to a partner of the company; `{ own_stock: true }` links a producer code to the company's own stock; `{ partner_id: null, own_stock: false }` unlinks it. Nothing else changes, and tickets never change"
    ),
    responses(
        (status = 200, description = "The code with its new link", body = ParticipantAliasBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `participant_alias:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such code or partner in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The code was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The company's own stock on a code that is not a producer (`own_stock_not_producer`), or a partner and the own stock together (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateParticipantAliasBody>,
) -> Result<Json<ParticipantAliasBody>, UseCaseError> {
    let response = usecases
        .update_participant_alias
        .handle(
            &actor,
            UpdateParticipantAliasRequest {
                id,
                partner_id: body.partner_id,
                own_stock: body.own_stock,
            },
        )
        .await?;
    Ok(Json(ParticipantAliasBody {
        data: ParticipantAliasData::new(&response.data, &response.labels),
    }))
}
