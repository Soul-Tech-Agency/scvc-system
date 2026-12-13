use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::{Channel, CompanyKind, Permission};
use shared_kernel::{Actor, Caller, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PartyState;
use super::common::MemberRole;
use crate::application::usecases::company::cancel_purge::{
    CancelCompanyPurgeRequest, CancelRemovedCompanyPurgeRequest,
};
use crate::application::usecases::company::get::GetCompanyRequest;
use crate::application::usecases::company::list::ListCompaniesRequest;
use crate::application::usecases::company::register::RegisterCompanyRequest;
use crate::application::usecases::company::remove::RemoveCompanyRequest;
use crate::application::usecases::company::request_purge::{
    RequestCompanyPurgeRequest, RequestRemovedCompanyPurgeRequest,
};
use crate::application::usecases::company::update::UpdateCompanyRequest;
use crate::application::usecases::company::update_assistant::UpdateCompanyAssistantRequest;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_logo::CompanyLogo;
use crate::enterprise::entities::company_purge_request::CompanyPurgeRequest;
use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus as PurgeStatus;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CompanyListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    removed: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompanyPurgeStatus {
    AwaitingCode,
    Scheduled,
    Canceled,
    Exporting,
}

impl From<PurgeStatus> for CompanyPurgeStatus {
    fn from(status: PurgeStatus) -> Self {
        match status {
            PurgeStatus::AwaitingCode => CompanyPurgeStatus::AwaitingCode,
            PurgeStatus::Scheduled => CompanyPurgeStatus::Scheduled,
            PurgeStatus::Canceled => CompanyPurgeStatus::Canceled,
            PurgeStatus::Exporting => CompanyPurgeStatus::Exporting,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyPurgeData {
    status: CompanyPurgeStatus,
    purge_at: DateTime<Utc>,
    requested_by: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    requested_by_name: Option<String>,
}

impl CompanyPurgeData {
    fn new(request: &CompanyPurgeRequest) -> Option<Self> {
        match request.status() {
            PurgeStatus::Scheduled | PurgeStatus::Exporting => Some(Self {
                status: request.status().into(),
                purge_at: request.purge_at()?,
                requested_by: request.requested_by(),
                requested_by_name: request.requested_by_name().map(str::to_string),
            }),
            PurgeStatus::AwaitingCode | PurgeStatus::Canceled => None,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestCompanyPurgeBody {
    channel: Channel,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyPurgeRequestData {
    id: Uuid,
    company_id: Uuid,
    requested_by: Uuid,
    channel: Channel,
    status: CompanyPurgeStatus,
    #[schema(required = true)]
    purge_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    canceled_by: Option<Uuid>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyPurgeRequestBody {
    data: CompanyPurgeRequestData,
}

impl From<&CompanyPurgeRequest> for CompanyPurgeRequestBody {
    fn from(request: &CompanyPurgeRequest) -> Self {
        Self {
            data: CompanyPurgeRequestData {
                id: request.id(),
                company_id: request.company_id(),
                requested_by: request.requested_by(),
                channel: request.channel(),
                status: request.status().into(),
                purge_at: request.purge_at(),
                canceled_by: request.canceled_by(),
                created_at: request.created_at(),
            },
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterCompanyBody {
    #[schema(example = "Cerealista Boa Safra")]
    name: String,
    #[schema(example = "11.222.333/0001-81")]
    document: String,
    kind: CompanyKind,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCompanyBody {
    name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCompanyAssistantBody {
    enabled: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MembershipData {
    member_id: Uuid,
    role: MemberRole,
    #[schema(example = json!(["partner:read"]))]
    permissions: Vec<String>,
    #[schema(example = json!(["partner:read"]))]
    effective_permissions: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyData {
    id: Uuid,
    name: String,
    #[schema(example = "11222333000181")]
    document: String,
    kind: CompanyKind,
    assistant_enabled: bool,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    membership: Option<MembershipData>,
    #[schema(required = true)]
    purge: Option<CompanyPurgeData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<CompanyLogoData>, required = false)]
    logo: Option<Option<CompanyLogoData>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyLogoData {
    #[schema(example = "image/png")]
    media_type: String,
    #[schema(example = 600)]
    width_px: u32,
    #[schema(example = 200)]
    height_px: u32,
    updated_at: DateTime<Utc>,
}

impl From<&CompanyLogo> for CompanyLogoData {
    fn from(logo: &CompanyLogo) -> Self {
        Self {
            media_type: logo.media_type().as_str().to_string(),
            width_px: logo.width_px(),
            height_px: logo.height_px(),
            updated_at: logo.updated_at(),
        }
    }
}

impl CompanyData {
    fn with_logo(mut self, logo: Option<&CompanyLogo>) -> Self {
        self.logo = Some(logo.map(CompanyLogoData::from));
        self
    }

    fn new(company: &Company, user_id: Option<Uuid>) -> Self {
        let membership = user_id
            .and_then(|user_id| company.active_member_of(user_id))
            .map(|member| MembershipData {
                member_id: member.id(),
                role: member.role().into(),
                permissions: member
                    .permissions()
                    .iter()
                    .map(|permission| Permission::as_str(permission).to_string())
                    .collect(),
                effective_permissions: super::member::effective_permissions_of(member),
            });

        Self {
            id: company.id(),
            name: company.name().to_string(),
            document: company.document().as_str().to_string(),
            kind: company.kind(),
            assistant_enabled: company.assistant_enabled(),
            created_at: company.created_at(),
            deleted_at: company.deleted_at(),
            membership,
            purge: company.purge_request().and_then(CompanyPurgeData::new),
            logo: None,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyBody {
    data: CompanyData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyListBody {
    data: Vec<CompanyData>,
    meta: PageMeta,
}

fn body(company: &Company, caller: &Caller) -> Json<CompanyBody> {
    Json(CompanyBody {
        data: CompanyData::new(company, caller.user_id()),
    })
}

#[utoipa::path(
    post,
    path = "/companies",
    operation_id = "party_company_register",
    tag = "party",
    security(("session" = [])),
    request_body = RegisterCompanyBody,
    responses(
        (status = 201, description = "The company, with the caller as its owner", body = CompanyBody),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a confirmed user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The user no longer exists (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another company has this document (`company_document_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    caller: Caller,
    ApiJson(request): ApiJson<RegisterCompanyBody>,
) -> Result<(StatusCode, Json<CompanyBody>), UseCaseError> {
    let response = usecases
        .register_company
        .handle(
            &caller,
            RegisterCompanyRequest {
                name: request.name,
                document: request.document,
                kind: request.kind,
            },
        )
        .await?;

    Ok((StatusCode::CREATED, body(&response.data, &caller)))
}

#[utoipa::path(
    get,
    path = "/companies",
    operation_id = "party_company_list",
    tag = "party",
    security(("session" = [])),
    params(CompanyListQuery),
    responses(
        (status = 200, description = "The active companies the user is a member of, newest first, each with the user's membership, its scheduled purge (`purge`, or `null`), and its logo (`logo`: `media_type`, `width_px`, `height_px`, `updated_at`, or `null` when it has none). With `removed=true`, the removed companies the user is an owner of instead, newest removal first, each with its purge scheduled or being exported", body = CompanyListBody),
        (status = 400, description = "Malformed query (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PartyState,
    caller: Caller,
    ApiQuery(query): ApiQuery<CompanyListQuery>,
) -> Result<Json<CompanyListBody>, UseCaseError> {
    let response = usecases
        .list_companies
        .handle(
            &caller,
            ListCompaniesRequest {
                page: query.page,
                per_page: query.per_page,
                removed: query.removed.unwrap_or(false),
            },
        )
        .await?;

    Ok(Json(CompanyListBody {
        data: response
            .data
            .iter()
            .map(|company| {
                let logo = response
                    .logos
                    .iter()
                    .find(|logo| logo.company_id() == company.id());
                CompanyData::new(company, caller.user_id()).with_logo(logo)
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/company",
    operation_id = "party_company_get",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The active company, with the caller's membership (`null` for an integration key) and its scheduled purge (`purge`: `purge_at`, `requested_by`, and `requested_by_name`, `null` when that user was removed; `purge` is `null` when none is scheduled), and its logo (`logo`: `media_type`, `width_px`, `height_px`, `updated_at`, or `null` when it has none)", body = CompanyBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of the company (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<Json<CompanyBody>, UseCaseError> {
    let response = usecases
        .get_company
        .handle(&actor, GetCompanyRequest)
        .await?;
    Ok(Json(CompanyBody {
        data: CompanyData::new(&response.data, actor.caller().user_id())
            .with_logo(response.logo.as_ref()),
    }))
}

#[utoipa::path(
    patch,
    path = "/company",
    operation_id = "party_company_update",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    request_body = UpdateCompanyBody,
    responses(
        (status = 200, description = "The company with its new name; the document and the kind never change", body = CompanyBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `company:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(request): ApiJson<UpdateCompanyBody>,
) -> Result<Json<CompanyBody>, UseCaseError> {
    let response = usecases
        .update_company
        .handle(&actor, UpdateCompanyRequest { name: request.name })
        .await?;
    Ok(body(&response.data, actor.caller()))
}

#[utoipa::path(
    put,
    path = "/company/assistant",
    operation_id = "party_company_update_assistant",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    request_body = UpdateCompanyAssistantBody,
    responses(
        (status = 200, description = "The company with `assistant_enabled` set; the same value as stored changes nothing. Disabling it ends every assistant connection of the company", body = CompanyBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner enables or disables the assistant; an integration key never does (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update_assistant(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(request): ApiJson<UpdateCompanyAssistantBody>,
) -> Result<Json<CompanyBody>, UseCaseError> {
    let response = usecases
        .update_company_assistant
        .handle(
            &actor,
            UpdateCompanyAssistantRequest {
                enabled: request.enabled,
            },
        )
        .await?;
    Ok(body(&response.data, actor.caller()))
}

#[utoipa::path(
    delete,
    path = "/company",
    operation_id = "party_company_remove",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The company, removed; its members are kept", body = CompanyBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner removes the company (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<Json<CompanyBody>, UseCaseError> {
    let response = usecases
        .remove_company
        .handle(&actor, RemoveCompanyRequest)
        .await?;
    Ok(body(&response.data, actor.caller()))
}

#[utoipa::path(
    post,
    path = "/company/purge",
    operation_id = "party_company_request_purge",
    tag = "party",
    security(("session" = [])),
    request_body(
        content = RequestCompanyPurgeBody,
        description = "Where the confirmation code goes: the owner's own e-mail or WhatsApp"
    ),
    responses(
        (status = 202, description = "The request, awaiting the code sent to the owner; nothing changes in the company until the code is confirmed in `auth`, and then the purge is scheduled 24 hours later. A new request replaces the one awaiting its code", body = CompanyPurgeRequestBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner asks (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company or the user does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A purge of the company is already scheduled or started (`purge_already_scheduled`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`); this route shares the budget of `/auth/*`, `POST /users`, and `POST /me/contact-changes`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn request_purge(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(body): ApiJson<RequestCompanyPurgeBody>,
) -> Result<(StatusCode, Json<CompanyPurgeRequestBody>), UseCaseError> {
    let response = usecases
        .request_company_purge
        .handle(
            &actor,
            RequestCompanyPurgeRequest {
                channel: body.channel,
            },
        )
        .await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(CompanyPurgeRequestBody::from(&response.data)),
    ))
}

#[utoipa::path(
    post,
    path = "/company/purge/cancel",
    operation_id = "party_company_cancel_purge",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The request, canceled by the caller; when it was scheduled, every owner is told", body = CompanyPurgeRequestBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner cancels (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist, or it has no request awaiting its code or scheduled (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel_purge(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<Json<CompanyPurgeRequestBody>, UseCaseError> {
    let response = usecases
        .cancel_company_purge
        .handle(&actor, CancelCompanyPurgeRequest)
        .await?;
    Ok(Json(CompanyPurgeRequestBody::from(&response.data)))
}

#[utoipa::path(
    post,
    path = "/companies/{id}/purge",
    operation_id = "party_company_request_purge_removed",
    tag = "party",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The id of a removed company the user is an owner of"),
    ),
    request_body(
        content = RequestCompanyPurgeBody,
        description = "Where the confirmation code goes: the owner's own e-mail or WhatsApp"
    ),
    responses(
        (status = 202, description = "The request, awaiting the code sent to the owner; the purge is scheduled 24 hours after the code is confirmed in `auth`. A new request replaces the one awaiting its code", body = CompanyPurgeRequestBody),
        (status = 400, description = "Malformed id or request, or an unknown field (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user, or not an owner of the company (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No removed company with this id of which the user is a member, or the user does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A purge of the company is already scheduled or started (`purge_already_scheduled`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`); this route shares the budget of `/auth/*`, `POST /users`, and `POST /me/contact-changes`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn request_removed_purge(
    State(usecases): PartyState,
    caller: Caller,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RequestCompanyPurgeBody>,
) -> Result<(StatusCode, Json<CompanyPurgeRequestBody>), UseCaseError> {
    let response = usecases
        .request_company_purge
        .handle_removed(
            &caller,
            RequestRemovedCompanyPurgeRequest {
                company_id: id,
                channel: body.channel,
            },
        )
        .await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(CompanyPurgeRequestBody::from(&response.data)),
    ))
}

#[utoipa::path(
    post,
    path = "/companies/{id}/purge/cancel",
    operation_id = "party_company_cancel_purge_removed",
    tag = "party",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The id of a removed company the user is an owner of"),
    ),
    responses(
        (status = 200, description = "The request, canceled by the caller; when it was scheduled, every owner is told", body = CompanyPurgeRequestBody),
        (status = 400, description = "Malformed id (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user, or not an owner of the company (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No removed company with this id of which the user is a member, or it has no request awaiting its code or scheduled (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The export already started and the request can no longer be canceled (`purge_not_cancelable`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel_removed_purge(
    State(usecases): PartyState,
    caller: Caller,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CompanyPurgeRequestBody>, UseCaseError> {
    let response = usecases
        .cancel_company_purge
        .handle_removed(&caller, CancelRemovedCompanyPurgeRequest { company_id: id })
        .await?;
    Ok(Json(CompanyPurgeRequestBody::from(&response.data)))
}

#[cfg(test)]
mod tests {
    use crate::enterprise::entities::company_purge_request::CompanyPurgeRequestRecord;

    use super::*;

    fn request(
        status: PurgeStatus,
        purge_at: Option<DateTime<Utc>>,
        requested_by_name: Option<&str>,
    ) -> CompanyPurgeRequest {
        CompanyPurgeRequest::restore(CompanyPurgeRequestRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            requested_by: Uuid::now_v7(),
            requested_by_name: requested_by_name.map(str::to_string),
            channel: Channel::Email,
            status,
            purge_at,
            canceled_by: None,
            created_at: Utc::now(),
        })
        .unwrap()
    }

    #[test]
    fn only_a_scheduled_or_exporting_request_is_shown_on_the_company() {
        let at = Some(Utc::now());

        assert!(CompanyPurgeData::new(&request(PurgeStatus::AwaitingCode, None, None)).is_none());
        assert!(CompanyPurgeData::new(&request(PurgeStatus::Canceled, at, None)).is_none());
        assert!(CompanyPurgeData::new(&request(PurgeStatus::Scheduled, at, None)).is_some());
        assert!(CompanyPurgeData::new(&request(PurgeStatus::Exporting, at, None)).is_some());
    }

    #[test]
    fn the_company_shows_the_date_who_asked_and_the_name_or_null() {
        let at = Utc::now();
        let named = request(PurgeStatus::Scheduled, Some(at), Some("Ana Souza"));
        let nameless = request(PurgeStatus::Exporting, Some(at), None);

        let named_json = serde_json::to_value(CompanyPurgeData::new(&named).unwrap()).unwrap();
        let nameless_json =
            serde_json::to_value(CompanyPurgeData::new(&nameless).unwrap()).unwrap();

        assert_eq!(named_json["status"], "scheduled");
        assert_eq!(
            named_json["requested_by"],
            serde_json::json!(named.requested_by())
        );
        assert_eq!(named_json["requested_by_name"], "Ana Souza");
        assert_eq!(named_json["purge_at"], serde_json::json!(at));
        assert_eq!(nameless_json["status"], "exporting");
        assert!(nameless_json["requested_by_name"].is_null());
        assert!(
            nameless_json
                .as_object()
                .unwrap()
                .contains_key("requested_by_name")
        );
    }

    #[test]
    fn the_company_read_carries_its_logo_or_null_and_the_writes_omit_it() {
        let owner_id = Uuid::now_v7();
        let company = crate::application::usecases::fixtures::company_owned_by(owner_id);
        let logo = crate::application::usecases::fixtures::logo_of(company.id());

        let with_logo =
            serde_json::to_value(CompanyData::new(&company, None).with_logo(Some(&logo))).unwrap();
        let without_logo =
            serde_json::to_value(CompanyData::new(&company, None).with_logo(None)).unwrap();
        let written = serde_json::to_value(CompanyData::new(&company, None)).unwrap();

        assert_eq!(
            with_logo["logo"],
            serde_json::json!({
                "media_type": "image/png",
                "width_px": 600,
                "height_px": 200,
                "updated_at": logo.updated_at(),
            })
        );
        assert!(without_logo["logo"].is_null());
        assert!(without_logo.as_object().unwrap().contains_key("logo"));
        assert!(!written.as_object().unwrap().contains_key("logo"));
    }

    #[test]
    fn the_request_body_keeps_every_field_even_when_null() {
        let awaiting = request(PurgeStatus::AwaitingCode, None, None);

        let json = serde_json::to_value(CompanyPurgeRequestBody::from(&awaiting)).unwrap();

        let data = json["data"].as_object().unwrap();
        assert_eq!(data["status"], "awaiting_code");
        assert_eq!(data["channel"], "email");
        assert!(data["purge_at"].is_null());
        assert!(data["canceled_by"].is_null());
        assert_eq!(data.len(), 8);
    }
}
