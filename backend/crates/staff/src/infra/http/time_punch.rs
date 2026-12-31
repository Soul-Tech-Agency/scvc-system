use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::http::{
    ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson, IdempotentRequest,
};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::StaffState;
use crate::application::usecases::time_punch::PunchLabels;
use crate::application::usecases::time_punch::add::AddPunchRequest;
use crate::application::usecases::time_punch::change::ChangePunchRequest;
use crate::application::usecases::time_punch::check_role::CheckRoleRequest;
use crate::application::usecases::time_punch::disregard::DisregardPunchRequest;
use crate::application::usecases::time_punch::list::ListTimePunchesRequest;
use crate::application::usecases::time_punch::list_own::ListOwnTimePunchesRequest;
use crate::application::usecases::time_punch::register_own::RegisterOwnPunchRequest;
use crate::enterprise::entities::time_punch::{RoleCheck, TimePunch};
use crate::enterprise::entities::time_punch_adjustment::TimePunchAdjustment;
use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;
use crate::enterprise::value_objects::pairing::PunchRole;
use crate::enterprise::value_objects::punch_origin::PunchOrigin;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PunchRoleData {
    Entrada,
    Saida,
}

impl From<PunchRole> for PunchRoleData {
    fn from(role: PunchRole) -> Self {
        match role {
            PunchRole::Entrada => Self::Entrada,
            PunchRole::Saida => Self::Saida,
        }
    }
}

impl From<PunchRoleData> for PunchRole {
    fn from(role: PunchRoleData) -> Self {
        match role {
            PunchRoleData::Entrada => Self::Entrada,
            PunchRoleData::Saida => Self::Saida,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PunchOriginData {
    Employee,
    Manager,
}

impl From<PunchOrigin> for PunchOriginData {
    fn from(origin: PunchOrigin) -> Self {
        match origin {
            PunchOrigin::Employee => Self::Employee,
            PunchOrigin::Manager => Self::Manager,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdjustmentKindData {
    Add,
    Change,
    Disregard,
}

impl From<AdjustmentKind> for AdjustmentKindData {
    fn from(kind: AdjustmentKind) -> Self {
        match kind {
            AdjustmentKind::Add => Self::Add,
            AdjustmentKind::Change => Self::Change,
            AdjustmentKind::Disregard => Self::Disregard,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisteredPunchData {
    id: Uuid,
    punched_at: DateTime<Utc>,
    role: PunchRoleData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisteredPunchBody {
    data: RegisteredPunchData,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddPunchBody {
    #[schema(example = "2026-10-16T17:30:00-03:00")]
    punched_at: Option<DateTime<Utc>>,
    #[schema(example = "Esqueceu de bater a saída")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePunchBody {
    punched_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    version: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DisregardPunchBody {
    #[schema(example = "Marcação em duplicidade")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckRoleBody {
    /// `true` keeps the role the employee picked; `false` goes back to the system's
    accept: bool,
    /// Required to go back to the system's
    #[schema(example = "Era a saída do almoço")]
    reason: Option<String>,
    version: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoleCheckData {
    accepted: bool,
    at: DateTime<Utc>,
    #[schema(required = true)]
    reason: Option<String>,
}

impl RoleCheckData {
    fn new(check: &RoleCheck, labels: &PunchLabels) -> Self {
        Self {
            accepted: check.accepted,
            at: check.at,
            reason: check.reason.clone().filter(|_| !labels.hides_role_reason()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdjustmentData {
    id: Uuid,
    kind: AdjustmentKindData,
    #[schema(required = true)]
    before: Option<DateTime<Utc>>,
    #[schema(required = true)]
    after: Option<DateTime<Utc>>,
    reason: String,
    adjusted_by: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    adjusted_by_name: Option<String>,
    created_at: DateTime<Utc>,
}

impl AdjustmentData {
    fn new(adjustment: &TimePunchAdjustment, labels: &PunchLabels) -> Self {
        Self {
            id: adjustment.id(),
            kind: adjustment.kind().into(),
            before: adjustment.before(),
            after: adjustment.after(),
            reason: adjustment.reason().to_string(),
            adjusted_by: adjustment.adjusted_by(),
            adjusted_by_name: labels
                .user_name(adjustment.adjusted_by())
                .map(str::to_string),
            created_at: adjustment.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimePunchData {
    id: Uuid,
    employee_id: Uuid,
    punched_at: DateTime<Utc>,
    origin: PunchOriginData,
    disregarded: bool,
    adjusted: bool,
    adjustments: Vec<AdjustmentData>,
    /// The role the employee picked against the system's suggestion; `null` when the order decides
    #[schema(required = true)]
    chosen_role: Option<PunchRoleData>,
    /// The office's check of `chosen_role`; `null` until then
    #[schema(required = true)]
    role_check: Option<RoleCheckData>,
    version: i64,
    created_at: DateTime<Utc>,
}

impl TimePunchData {
    fn new(punch: &TimePunch, labels: &PunchLabels) -> Self {
        Self {
            id: punch.id(),
            employee_id: punch.employee_id(),
            punched_at: punch.punched_at(),
            origin: punch.origin().into(),
            disregarded: punch.disregarded(),
            adjusted: labels.adjusted(punch.id()),
            adjustments: labels
                .adjustments_of(punch.id())
                .iter()
                .map(|adjustment| AdjustmentData::new(adjustment, labels))
                .collect(),
            chosen_role: punch.choice().map(|choice| choice.role.into()),
            role_check: punch
                .choice()
                .and_then(|choice| choice.check.as_ref())
                .map(|check| RoleCheckData::new(check, labels)),
            version: punch.version(),
            created_at: punch.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimePunchBody {
    data: TimePunchData,
}

impl TimePunchBody {
    fn new(punch: &TimePunch, labels: &PunchLabels) -> Self {
        Self {
            data: TimePunchData::new(punch, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PunchPageMeta {
    page: u32,
    per_page: u32,
    total: i64,
    server_time: DateTime<Utc>,
}

impl PunchPageMeta {
    fn new(meta: PageMeta, server_time: DateTime<Utc>) -> Self {
        Self {
            page: meta.page,
            per_page: meta.per_page,
            total: meta.total,
            server_time,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TimePunchListBody {
    data: Vec<TimePunchData>,
    meta: PunchPageMeta,
}

impl TimePunchListBody {
    fn new(
        punches: &[TimePunch],
        labels: &PunchLabels,
        meta: PageMeta,
        server_time: DateTime<Utc>,
    ) -> Self {
        Self {
            data: punches
                .iter()
                .map(|punch| TimePunchData::new(punch, labels))
                .collect(),
            meta: PunchPageMeta::new(meta, server_time),
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TimePunchListQuery {
    employee_id: Option<Uuid>,
    #[param(example = "2026-10-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-10-31")]
    to: Option<NaiveDate>,
    adjusted: Option<bool>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OwnTimePunchListQuery {
    #[param(example = "2026-10-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-10-31")]
    to: Option<NaiveDate>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<Uuid>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterOwnPunchBody {
    /// `meta.last_punch_id` of the caller's own sheet, as read; `null` for none; absent, it isn't checked
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    last_punch_id: Option<Option<Uuid>>,
    /// The role the employee picked; absent, or the same as the suggestion, the order decides
    role: Option<PunchRoleData>,
}

#[utoipa::path(
    post,
    path = "/time-punches",
    operation_id = "staff_time_punch_register_own",
    tag = "staff",
    security(("session" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per punch, sent again with every retry of the same punch; another punch takes another key. For 7 days, the same key answers the punch the first request saved, at its time, and saves nothing")),
    request_body = Option<RegisterOwnPunchBody>,
    responses(
        (status = 200, description = "The same `Idempotency-Key` again: the punch the first request saved, with its own time; nothing is saved", body = RegisteredPunchBody),
        (status = 201, description = "The punch, at the server's time, and its place in the pairs right after it was saved (`entrada` or `saida`); no permission needed", body = RegisteredPunchBody),
        (status = 400, description = "Malformed `Idempotency-Key` or body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 409, description = "The employee was removed, or one of his months was closed, at the same time (`conflict`); punch again. Or his latest punch isn't `last_punch_id` any more (`punches_changed`): nothing is recorded, read the sheet again", body = ErrorBody),
        (status = 422, description = "The caller isn't a current employee of the company (`not_an_employee`); the `Idempotency-Key` was already used in another request, or its punch is of another employee the account was linked to (`idempotency_key_reused`), or the punch was disregarded since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register_own(
    State(usecases): StaffState,
    actor: Actor,
    IdempotentRequest(retry): IdempotentRequest,
    body: Option<ApiJson<Option<RegisterOwnPunchBody>>>,
) -> Result<(StatusCode, Json<RegisteredPunchBody>), UseCaseError> {
    let body = body.and_then(|ApiJson(body)| body).unwrap_or_default();
    let response = usecases
        .register_own_punch
        .handle(
            &actor,
            RegisterOwnPunchRequest {
                last_punch_id: body.last_punch_id,
                role: body.role.map(Into::into),
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(RegisteredPunchBody {
            data: RegisteredPunchData {
                id: response.data.id(),
                punched_at: response.data.punched_at(),
                role: response.role.into(),
            },
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/time-punches",
    operation_id = "staff_time_punch_list",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(TimePunchListQuery),
    responses(
        (status = 200, description = "The company's punches, disregarded included, by `punched_at`, then `id`, each with its adjustments; `from` and `to` are Brasília dates; `adjusted` filters the punches added or changed by a manager; `meta.server_time` is the server's time", body = TimePunchListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, or `to` before `from` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): StaffState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TimePunchListQuery>,
) -> Result<Json<TimePunchListBody>, UseCaseError> {
    let response = usecases
        .list_time_punches
        .handle(
            &actor,
            ListTimePunchesRequest {
                employee_id: query.employee_id,
                from: query.from,
                to: query.to,
                adjusted: query.adjusted,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(TimePunchListBody::new(
        &response.data,
        &response.labels,
        response.meta,
        response.server_time,
    )))
}

#[utoipa::path(
    get,
    path = "/employees/me/time-punches",
    operation_id = "staff_time_punch_list_own",
    tag = "staff",
    security(("session" = [])),
    params(OwnTimePunchListQuery),
    responses(
        (status = 200, description = "The caller's own punches, as `GET /time-punches`; no permission needed", body = TimePunchListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 422, description = "The caller isn't a current employee of the company (`not_an_employee`), or an invalid page or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_own(
    State(usecases): StaffState,
    actor: Actor,
    ApiQuery(query): ApiQuery<OwnTimePunchListQuery>,
) -> Result<Json<TimePunchListBody>, UseCaseError> {
    let response = usecases
        .list_own_time_punches
        .handle(
            &actor,
            ListOwnTimePunchesRequest {
                from: query.from,
                to: query.to,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(TimePunchListBody::new(
        &response.data,
        &response.labels,
        response.meta,
        response.server_time,
    )))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/time-punches",
    operation_id = "staff_time_punch_add",
    tag = "staff",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The employee's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per punch, sent again with every retry of the same request. For 7 days, the same key and body answer the punch the first request saved, and save nothing"),
    ),
    request_body = AddPunchBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the punch the first request saved, as it is now; nothing is saved", body = TimePunchBody),
        (status = 201, description = "The punch added by the manager, to the minute, with its `add` adjustment", body = TimePunchBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A month was closed or the employee changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "It touches a closed month (`month_closed`), or invalid data (`invalid`, with `field`: `punched_at`, `reason`); the `Idempotency-Key` already saved a punch with another body, or one adjusted since for a caller without `time_punch:read` (`idempotency_key_reused`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn add(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<AddPunchBody>,
) -> Result<(StatusCode, Json<TimePunchBody>), UseCaseError> {
    let response = usecases
        .add_punch
        .handle(
            &actor,
            AddPunchRequest {
                employee_id,
                punched_at: body.punched_at,
                reason: body.reason,
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(TimePunchBody::new(&response.data, &response.labels)),
    ))
}

#[utoipa::path(
    patch,
    path = "/time-punches/{id}",
    operation_id = "staff_time_punch_change",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The punch's id")),
    request_body(
        content = ChangePunchBody,
        description = "The new time (to the minute), the reason, and optionally the `version` read; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The punch at its new time, with its `change` adjustment keeping the original", body = TimePunchBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such punch in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another `version`, or a month closed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The punch was disregarded (`punch_disregarded`), it touches a closed month (`month_closed`), or invalid data (`invalid`, with `field`: `punched_at`, `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn change(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ChangePunchBody>,
) -> Result<Json<TimePunchBody>, UseCaseError> {
    let response = usecases
        .change_punch
        .handle(
            &actor,
            ChangePunchRequest {
                id,
                punched_at: body.punched_at,
                reason: body.reason,
                version: body.version,
            },
        )
        .await?;
    Ok(Json(TimePunchBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/time-punches/{id}/disregard",
    operation_id = "staff_time_punch_disregard",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The punch's id")),
    request_body = DisregardPunchBody,
    responses(
        (status = 200, description = "The punch, disregarded: it stays visible and leaves the pairs and hours", body = TimePunchBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such punch in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The punch changed or a month was closed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Already disregarded (`punch_disregarded`), it touches a closed month (`month_closed`), or no reason (`invalid`, with `field` `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn disregard(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<DisregardPunchBody>,
) -> Result<Json<TimePunchBody>, UseCaseError> {
    let response = usecases
        .disregard_punch
        .handle(
            &actor,
            DisregardPunchRequest {
                id,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(TimePunchBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/time-punches/{id}/check-role",
    operation_id = "staff_time_punch_check_role",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The punch's id")),
    request_body = CheckRoleBody,
    responses(
        (status = 200, description = "The punch, with the check of the role the employee picked: accepted, it goes on deciding the pair; otherwise the order decides again", body = TimePunchBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such punch in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another `version`, or a month closed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The punch has no picked role to check (`role_not_to_check`), was disregarded (`punch_disregarded`), goes back to the order in a closed month (`month_closed`), or has no reason to go back to the system's role (`invalid`, with `field` `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn check_role(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CheckRoleBody>,
) -> Result<Json<TimePunchBody>, UseCaseError> {
    let response = usecases
        .check_role
        .handle(
            &actor,
            CheckRoleRequest {
                id,
                accept: body.accept,
                reason: body.reason,
                version: body.version,
            },
        )
        .await?;
    Ok(Json(TimePunchBody::new(&response.data, &response.labels)))
}
