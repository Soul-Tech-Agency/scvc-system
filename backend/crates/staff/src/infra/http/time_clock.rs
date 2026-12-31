use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::StaffState;
use crate::application::usecases::time_clock::TimeClockAccess;
use crate::application::usecases::time_clock::get::GetTimeClockAccessRequest;
use crate::application::usecases::time_clock::invite::InviteToTimeClockRequest;
use crate::application::usecases::time_clock::release::ReleaseTimeClockRequest;
use crate::application::usecases::time_clock::show_name::ShowAccountNameRequest;

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimeClockStateData {
    /// Never invited, or the invitation is over.
    NotInvited,
    /// Invited, and the phone has no confirmed account.
    Invited,
    /// The invited phone has a confirmed account, to be released.
    Registered,
    /// Linked to an account that is a member; it punches from `ready_from` on.
    Ready,
    /// Linked to an account that isn't a member of the company.
    NotAMember,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeClockAccessData {
    pub state: TimeClockStateData,
    pub phone: Option<String>,
    pub invited_at: Option<DateTime<Utc>>,
    /// The invited phone isn't the main one of the employee's register; `null` when it has none.
    pub differs_from_register: Option<bool>,
    /// The admission, while it is in the future.
    pub ready_from: Option<NaiveDate>,
}

impl From<TimeClockAccess> for TimeClockAccessData {
    fn from(access: TimeClockAccess) -> Self {
        let empty = Self {
            state: TimeClockStateData::NotInvited,
            phone: None,
            invited_at: None,
            differs_from_register: None,
            ready_from: None,
        };
        match access {
            TimeClockAccess::NotInvited => empty,
            TimeClockAccess::Invited {
                phone,
                invited_at,
                differs_from_register,
            } => Self {
                state: TimeClockStateData::Invited,
                phone: Some(phone.as_str().to_string()),
                invited_at: Some(invited_at),
                differs_from_register,
                ..empty
            },
            TimeClockAccess::Registered {
                phone,
                invited_at,
                differs_from_register,
            } => Self {
                state: TimeClockStateData::Registered,
                phone: Some(phone.as_str().to_string()),
                invited_at: Some(invited_at),
                differs_from_register,
                ..empty
            },
            TimeClockAccess::Ready { phone, from } => Self {
                state: TimeClockStateData::Ready,
                phone: Some(phone),
                ready_from: from,
                ..empty
            },
            TimeClockAccess::NotAMember => Self {
                state: TimeClockStateData::NotAMember,
                ..empty
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimeClockAccessBody {
    pub data: TimeClockAccessData,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InviteBody {
    pub phone: String,
}

#[derive(Serialize, ToSchema)]
pub struct AccountNameData {
    /// The first name and the initials of the surnames.
    pub name: String,
    pub phone: String,
    /// Sent back by the release; valid for 10 minutes, once.
    pub reference: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct AccountNameBody {
    pub data: AccountNameData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseBody {
    pub reference: Uuid,
}

#[utoipa::path(
    get,
    path = "/employees/{id}/time-clock",
    operation_id = "staff_time_clock_get",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    responses(
        (status = 200, description = "How far the employee is from punching the clock on his phone; never the name of the account", body = TimeClockAccessBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key, or missing `employee:read`, `employee:update`, `time_punch:update`, or `member:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 429, description = "Too many requests (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
) -> Result<Json<TimeClockAccessBody>, UseCaseError> {
    let response = usecases
        .get_time_clock
        .handle(&actor, GetTimeClockAccessRequest { employee_id })
        .await?;
    Ok(Json(TimeClockAccessBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/time-clock/invitation",
    operation_id = "staff_time_clock_invite",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body = InviteBody,
    responses(
        (status = 200, description = "The invitation recorded, in place of an earlier one; nothing is sent, and no account or member is created", body = TimeClockAccessBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key, or missing `employee:read`, `employee:update`, `time_punch:update`, or `member:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The employee is linked to an account, terminated, or without a partner, removed or purged (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid phone (`invalid`, with `field` `phone`)", body = ErrorBody),
        (status = 429, description = "Too many requests (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn invite(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<InviteBody>,
) -> Result<Json<TimeClockAccessBody>, UseCaseError> {
    let response = usecases
        .invite_to_time_clock
        .handle(
            &actor,
            InviteToTimeClockRequest {
                employee_id,
                phone: body.phone,
            },
        )
        .await?;
    Ok(Json(TimeClockAccessBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/time-clock/account-name",
    operation_id = "staff_time_clock_show_account_name",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    responses(
        (status = 200, description = "The name of the account of the invited phone, cut, with the reference the release sends back", body = AccountNameBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key, or missing `employee:read`, `employee:update`, `time_punch:update`, or `member:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The employee has no invitation in force, the phone has no confirmed account, or the employee is linked or terminated (`conflict`)", body = ErrorBody),
        (status = 429, description = "Too many requests (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn show_name(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
) -> Result<Json<AccountNameBody>, UseCaseError> {
    let response = usecases
        .show_account_name
        .handle(&actor, ShowAccountNameRequest { employee_id })
        .await?;
    Ok(Json(AccountNameBody {
        data: AccountNameData {
            name: response.name,
            phone: response.phone.as_str().to_string(),
            reference: response.reference,
        },
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/time-clock/release",
    operation_id = "staff_time_clock_release",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body = ReleaseBody,
    responses(
        (status = 200, description = "The account shown is linked to the employee; it becomes a member without permissions right after, or keeps the access it already has", body = TimeClockAccessBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key, or missing `employee:read`, `employee:update`, `time_punch:update`, or `member:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The reference is over or was used, the invitation or its account changed, the employee is linked or terminated (`conflict`), or the account is linked to another employee (`employee_account_in_use`)", body = ErrorBody),
        (status = 429, description = "Too many requests (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn release(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReleaseBody>,
) -> Result<Json<TimeClockAccessBody>, UseCaseError> {
    let response = usecases
        .release_time_clock
        .handle(
            &actor,
            ReleaseTimeClockRequest {
                employee_id,
                reference: body.reference,
            },
        )
        .await?;
    Ok(Json(TimeClockAccessBody {
        data: response.data.into(),
    }))
}
