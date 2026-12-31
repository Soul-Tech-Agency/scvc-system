use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::{Permission, effective_permissions};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PartyState;
use super::common::{MemberRole, PageQuery};
use crate::application::repositories::traits::member_repository::{MemberDetails, MemberName};
use crate::application::usecases::member::get::GetMemberRequest;
use crate::application::usecases::member::list::ListMembersRequest;
use crate::application::usecases::member::list_names::ListMemberNamesRequest;
use crate::application::usecases::member::purge::PurgeMemberRequest;
use crate::application::usecases::member::register::RegisterMemberRequest;
use crate::application::usecases::member::remove::RemoveMemberRequest;
use crate::application::usecases::member::update::UpdateMemberRequest;
use crate::enterprise::entities::member::Member;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterMemberBody {
    #[schema(example = "ana@example.com")]
    contact: String,
    role: MemberRole,
    #[serde(default)]
    #[schema(example = json!(["ticket:read"]))]
    permissions: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMemberBody {
    role: Option<MemberRole>,
    permissions: Option<Vec<String>>,
    current_role: Option<MemberRole>,
    current_permissions: Option<Vec<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberData {
    id: Uuid,
    user_id: Uuid,
    role: MemberRole,
    permissions: Vec<String>,
    #[schema(example = json!(["camera:read", "camera:watch"]))]
    effective_permissions: Vec<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberBody {
    data: MemberData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberDetailsData {
    id: Uuid,
    user_id: Uuid,
    name: String,
    #[schema(example = "ana@example.com", required = true)]
    email: Option<String>,
    #[schema(example = "+5514999999999")]
    phone: String,
    role: MemberRole,
    permissions: Vec<String>,
    #[schema(example = json!(["camera:read", "camera:watch"]))]
    effective_permissions: Vec<String>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberDetailsBody {
    data: MemberDetailsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberListBody {
    data: Vec<MemberDetailsData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MemberNameListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "joao")]
    search: Option<String>,
}

/// Only the user id and the name: no member id, role, permissions, e-mail or phone.
#[derive(Debug, Serialize, ToSchema)]
pub struct MemberNameData {
    user_id: Uuid,
    #[schema(example = "João da Silva")]
    name: String,
}

impl From<&MemberName> for MemberNameData {
    fn from(member: &MemberName) -> Self {
        Self {
            user_id: member.user_id,
            name: member.name.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberNameListBody {
    data: Vec<MemberNameData>,
    meta: PageMeta,
}

fn permissions_of(member: &Member) -> Vec<String> {
    member
        .permissions()
        .iter()
        .map(|permission| Permission::as_str(permission).to_string())
        .collect()
}

pub(super) fn effective_permissions_of(member: &Member) -> Vec<String> {
    let granted: Vec<Permission> = member.permissions().iter().cloned().collect();
    effective_permissions(&granted)
        .iter()
        .map(|permission| permission.as_str().to_string())
        .collect()
}

impl From<&Member> for MemberBody {
    fn from(member: &Member) -> Self {
        Self {
            data: MemberData {
                id: member.id(),
                user_id: member.user_id(),
                role: member.role().into(),
                permissions: permissions_of(member),
                effective_permissions: effective_permissions_of(member),
                created_at: member.created_at(),
                deleted_at: member.deleted_at(),
            },
        }
    }
}

impl From<&MemberDetails> for MemberDetailsData {
    fn from(details: &MemberDetails) -> Self {
        Self {
            id: details.member.id(),
            user_id: details.member.user_id(),
            name: details.name.clone(),
            email: details
                .email
                .as_ref()
                .map(|email| email.as_str().to_string()),
            phone: details.phone.as_str().to_string(),
            role: details.member.role().into(),
            permissions: permissions_of(&details.member),
            effective_permissions: effective_permissions_of(&details.member),
            created_at: details.member.created_at(),
        }
    }
}

#[utoipa::path(
    post,
    path = "/members",
    operation_id = "party_member_register",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterMemberBody,
    responses(
        (status = 201, description = "The person, found by e-mail or phone, is now a member", body = MemberBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `member:create`, granting a permission the caller lacks, or adding an owner without being one; or permissions that show each person's pay, given by who does not see it, whose `message` says why (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "The person is already a member (`member_already_exists`)", body = ErrorBody),
        (status = 422, description = "No confirmed account with this contact (`user_not_found`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP, sharing the budget of `/auth/*`, `POST /users`, and `POST /me/contact-changes`, or more than 20 members added by this user in an hour (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterMemberBody>,
) -> Result<(StatusCode, Json<MemberBody>), UseCaseError> {
    let response = usecases
        .register_member
        .handle(
            &actor,
            RegisterMemberRequest {
                contact: body.contact,
                role: body.role.into(),
                permissions: body.permissions,
            },
        )
        .await?;

    Ok((StatusCode::CREATED, Json(MemberBody::from(&response.data))))
}

#[utoipa::path(
    get,
    path = "/members",
    operation_id = "party_member_list",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        PageQuery,
    ),
    responses(
        (status = 200, description = "The company's members, newest first, with each user's name, e-mail, and phone", body = MemberListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `member:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PartyState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<MemberListBody>, UseCaseError> {
    let response = usecases
        .list_members
        .handle(
            &actor,
            ListMembersRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(MemberListBody {
        data: response.data.iter().map(MemberDetailsData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/member-names",
    operation_id = "party_member_list_names",
    tag = "party",
    security(("session" = [])),
    params(MemberNameListQuery),
    responses(
        (status = 200, description = "The `user_id` and `name` of the company's members, for other modules' pickers, ordered by name, then `user_id`; `search` finds the names that contain it, without case, accents or punctuation, and a blank `search` lists every member. Any member may read it; it needs no permission", body = MemberNameListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_names(
    State(usecases): PartyState,
    actor: Actor,
    ApiQuery(query): ApiQuery<MemberNameListQuery>,
) -> Result<Json<MemberNameListBody>, UseCaseError> {
    let response = usecases
        .list_member_names
        .handle(
            &actor,
            ListMemberNamesRequest {
                search: query.search,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(MemberNameListBody {
        data: response.data.iter().map(MemberNameData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/members/{id}",
    operation_id = "party_member_get",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The member's id"),
    ),
    responses(
        (status = 200, description = "The member, with the user's name, e-mail, and phone", body = MemberDetailsBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `member:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such member in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<MemberDetailsBody>, UseCaseError> {
    let response = usecases
        .get_member
        .handle(&actor, GetMemberRequest { id })
        .await?;
    Ok(Json(MemberDetailsBody {
        data: MemberDetailsData::from(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/members/{id}",
    operation_id = "party_member_update",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The member's id"),
    ),
    request_body(
        content = UpdateMemberBody,
        description = "The fields that change and, optionally, the values the client read (`current_role`, `current_permissions`)"
    ),
    responses(
        (status = 200, description = "The member with the new role and permissions", body = MemberBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `member:update`, granting a permission the caller lacks, or changing or making an owner without being one; or permissions that start to show each person's pay, left by who does not see it, the member included, whose `message` says why (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such member in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The stored values are not `current_role` or `current_permissions`, or the company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The company would have no owner (`last_owner`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateMemberBody>,
) -> Result<Json<MemberBody>, UseCaseError> {
    let response = usecases
        .update_member
        .handle(
            &actor,
            UpdateMemberRequest {
                id,
                role: body.role.map(Into::into),
                permissions: body.permissions,
                current_role: body.current_role.map(Into::into),
                current_permissions: body.current_permissions,
            },
        )
        .await?;
    Ok(Json(MemberBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/members/{id}",
    operation_id = "party_member_remove",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The member's id"),
    ),
    responses(
        (status = 200, description = "The member, removed; any member can remove their own membership", body = MemberBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `member:delete`, or removing an owner without being one (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such member in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The company would have no owner (`last_owner`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<MemberBody>, UseCaseError> {
    let response = usecases
        .remove_member
        .handle(&actor, RemoveMemberRequest { id })
        .await?;
    Ok(Json(MemberBody::from(&response.data)))
}

#[utoipa::path(
    post,
    path = "/members/{id}/purge",
    operation_id = "party_member_purge",
    tag = "party",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The member's id"),
    ),
    responses(
        (status = 200, description = "The member as it was before being deleted for good", body = MemberBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such member in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The company was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The company would have no owner (`last_owner`), or it is who created the company, less than 24 hours ago (`company_too_recent`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<MemberBody>, UseCaseError> {
    let response = usecases
        .purge_member
        .handle(&actor, PurgeMemberRequest { id })
        .await?;
    Ok(Json(MemberBody::from(&response.data)))
}
