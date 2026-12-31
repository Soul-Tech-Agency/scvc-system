use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::StaffState;
use crate::application::usecases::absence::register::RegisterAbsenceRequest;
use crate::application::usecases::absence::remove::RemoveAbsenceRequest;
use crate::enterprise::entities::absence::Absence;
use crate::enterprise::value_objects::absence_kind::AbsenceKind;

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AbsenceKindData {
    Vacation,
    DayOff,
    JustifiedAbsence,
    Absence,
}

impl From<AbsenceKind> for AbsenceKindData {
    fn from(kind: AbsenceKind) -> Self {
        match kind {
            AbsenceKind::Vacation => Self::Vacation,
            AbsenceKind::DayOff => Self::DayOff,
            AbsenceKind::JustifiedAbsence => Self::JustifiedAbsence,
            AbsenceKind::Absence => Self::Absence,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AbsenceData {
    id: Uuid,
    kind: AbsenceKindData,
    #[schema(example = "2026-10-19")]
    starts_on: NaiveDate,
    /// The last day, included
    #[schema(example = "2026-10-30")]
    ends_on: NaiveDate,
}

impl AbsenceData {
    pub fn new(absence: &Absence) -> Self {
        Self {
            id: absence.id(),
            kind: absence.kind().into(),
            starts_on: absence.starts_on(),
            ends_on: absence.ends_on(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AbsenceBody {
    data: AbsenceData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterAbsenceBody {
    #[schema(value_type = Option<AbsenceKindData>)]
    kind: Option<String>,
    #[schema(example = "2026-10-19")]
    starts_on: Option<NaiveDate>,
    /// The last day, included
    #[schema(example = "2026-10-30")]
    ends_on: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/employees/{id}/absences",
    operation_id = "staff_absence_register",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body = RegisterAbsenceBody,
    responses(
        (status = 201, description = "The absence; no reason and no file are taken or kept", body = AbsenceBody),
        (status = 400, description = "Malformed request, a reason or any other field included (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A month was closed or reopened, or his record, schedules or absences changed, at the same time (`conflict`); try again", body = ErrorBody),
        (status = 422, description = "Not a registered employee (`only_registered`), a day in a closed month (`month_closed`), another absence on one of the days (`absence_overlaps`, its message has the day), or invalid data (`invalid`, with `field`: `kind`, `starts_on`, `ends_on`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RegisterAbsenceBody>,
) -> Result<(StatusCode, Json<AbsenceBody>), UseCaseError> {
    let response = usecases
        .register_absence
        .handle(
            &actor,
            RegisterAbsenceRequest {
                employee_id,
                kind: body.kind,
                starts_on: body.starts_on,
                ends_on: body.ends_on,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(AbsenceBody {
            data: AbsenceData::new(&response.data),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/absences/{id}",
    operation_id = "staff_absence_remove",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The absence's id")),
    responses(
        (status = 204, description = "Removed, all its days"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such absence in the company, or already removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A month was closed or reopened, or his record, schedules or absences changed, at the same time (`conflict`); try again", body = ErrorBody),
        (status = 422, description = "A day in a closed month (`month_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .remove_absence
        .handle(&actor, RemoveAbsenceRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
