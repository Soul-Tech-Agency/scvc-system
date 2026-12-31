use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{StaffState, present};
use crate::application::usecases::work_schedule::list::ListWorkSchedulesRequest;
use crate::application::usecases::work_schedule::remove::RemoveWorkScheduleRequest;
use crate::application::usecases::work_schedule::set::SetWorkScheduleRequest;
use crate::enterprise::entities::work_schedule::WorkSchedule;

#[derive(Debug, Serialize, ToSchema)]
pub struct WorkScheduleData {
    /// In force from this day until the next schedule's
    #[schema(example = "2026-10-01")]
    starts_on: NaiveDate,
    /// The minutes expected from Monday to Sunday; all 0 ends the expected hours
    #[schema(example = json!([480, 480, 480, 480, 480, 240, 0]))]
    minutes: Vec<i32>,
    /// When it was last saved, to be sent back with a change of it
    updated_at: DateTime<Utc>,
}

impl WorkScheduleData {
    fn new(schedule: &WorkSchedule) -> Self {
        Self {
            starts_on: schedule.starts_on(),
            minutes: schedule.minutes().to_vec(),
            updated_at: schedule.saved_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WorkScheduleBody {
    data: WorkScheduleData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WorkScheduleListBody {
    data: Vec<WorkScheduleData>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetWorkScheduleBody {
    /// The minutes expected from Monday to Sunday, 0 to 1440 each; all 0 ends the expected hours
    #[schema(example = json!([480, 480, 480, 480, 480, 240, 0]), min_items = 7, max_items = 7)]
    minutes: Vec<i32>,
    /// The `updated_at` of this day's schedule as it was read, `null` when there was none; without it, nothing is compared
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<DateTime<Utc>>)]
    updated_at: Option<Option<DateTime<Utc>>>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveWorkScheduleQuery {
    /// The schedule's `updated_at` as it was read; without it, nothing is compared
    updated_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    get,
    path = "/employees/{id}/work-schedules",
    operation_id = "staff_work_schedule_list",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    responses(
        (status = 200, description = "The hours expected of a registered employee on each weekday, newest first; not paginated", body = WorkScheduleListBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed; also to an employee without `time_punch:read` (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
) -> Result<Json<WorkScheduleListBody>, UseCaseError> {
    let response = usecases
        .list_work_schedules
        .handle(&actor, ListWorkSchedulesRequest { employee_id })
        .await?;
    Ok(Json(WorkScheduleListBody {
        data: response.data.iter().map(WorkScheduleData::new).collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/employees/{id}/work-schedules/{starts_on}",
    operation_id = "staff_work_schedule_set",
    tag = "staff",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The employee's id"),
        ("starts_on" = NaiveDate, Path, description = "The first day of the schedule, `yyyy-mm-dd`", example = "2026-10-01"),
    ),
    request_body = SetWorkScheduleBody,
    responses(
        (status = 200, description = "The schedule in force from `starts_on`, in place of one with the same day; it only shows the difference, and changes no payment", body = WorkScheduleBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The schedule isn't the one of `updated_at` any more, or a month was closed or reopened, or his record, schedules or absences changed, at the same time (`conflict`); read it again", body = ErrorBody),
        (status = 422, description = "Not a registered employee (`only_registered`), a closed month would change (`month_closed`, its message has the month and the first day allowed), or not 7 amounts of 0 to 1440 (`invalid`, with `field` `minutes`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath((employee_id, starts_on)): ApiPath<(Uuid, NaiveDate)>,
    ApiJson(body): ApiJson<SetWorkScheduleBody>,
) -> Result<Json<WorkScheduleBody>, UseCaseError> {
    let response = usecases
        .set_work_schedule
        .handle(
            &actor,
            SetWorkScheduleRequest {
                employee_id,
                starts_on,
                minutes: body.minutes,
                seen: body.updated_at,
            },
        )
        .await?;
    Ok(Json(WorkScheduleBody {
        data: WorkScheduleData::new(&response.data),
    }))
}

#[utoipa::path(
    delete,
    path = "/employees/{id}/work-schedules/{starts_on}",
    operation_id = "staff_work_schedule_remove",
    tag = "staff",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The employee's id"),
        ("starts_on" = NaiveDate, Path, description = "The first day of the schedule, `yyyy-mm-dd`", example = "2026-10-01"),
        RemoveWorkScheduleQuery,
    ),
    responses(
        (status = 204, description = "Removed: its days go back to the schedule before it, or to none"),
        (status = 400, description = "Malformed id, date or `updated_at` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `time_punch:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or schedule of his from that day (`not_found`)", body = ErrorBody),
        (status = 409, description = "The schedule isn't the one of `updated_at` any more, or a month was closed or reopened, or his record, schedules or absences changed, at the same time (`conflict`); read it again", body = ErrorBody),
        (status = 422, description = "A closed month would change (`month_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath((employee_id, starts_on)): ApiPath<(Uuid, NaiveDate)>,
    ApiQuery(query): ApiQuery<RemoveWorkScheduleQuery>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .remove_work_schedule
        .handle(
            &actor,
            RemoveWorkScheduleRequest {
                employee_id,
                starts_on,
                seen: query.updated_at,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
