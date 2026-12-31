use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    PersonData, PersonKindData, RefData, ResponsibleData, RunSituationData, TasksState, area_ref,
    sector_ref,
};
use crate::application::usecases::labels::Labels;
use crate::application::usecases::routine_run::conclude::ConcludeRoutineRunRequest;
use crate::application::usecases::routine_run::get::GetRoutineRunRequest;
use crate::application::usecases::routine_run::list::ListRoutineRunsRequest;
use crate::application::usecases::routine_run::list_mine::ListMyRoutineRunsRequest;
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::run_situation::RunSituation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatusData {
    Pending,
    Done,
}

impl RunStatusData {
    pub(super) fn of(run: &RoutineRun) -> Self {
        if run.conclusion.is_some() {
            Self::Done
        } else {
            Self::Pending
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunItemData {
    item_id: Uuid,
    #[schema(example = "Ração")]
    text: String,
    /// `false` until the run is concluded.
    checked: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineRunData {
    id: Uuid,
    routine_id: Uuid,
    day: NaiveDate,
    /// This and the fields down to `items` are the routine's when the run was made.
    #[schema(example = "Tratar as galinhas")]
    title: String,
    area: RefData,
    #[schema(required = true)]
    sector: Option<RefData>,
    responsibles: Vec<ResponsibleData>,
    items: Vec<RunItemData>,
    status: RunStatusData,
    /// Não feita: still pending after its day.
    not_done: bool,
    /// Concluded after its day.
    late: bool,
    #[schema(required = true)]
    concluded_by: Option<PersonData>,
    #[schema(required = true)]
    concluded_at: Option<DateTime<Utc>>,
    caller_is_responsible: bool,
}

impl RoutineRunData {
    fn new(run: &RoutineRun, labels: &Labels) -> Self {
        Self {
            id: run.id,
            routine_id: run.routine_id,
            day: run.day,
            title: run.title.clone(),
            area: area_ref(run.area_id, labels),
            sector: run.sector_id.map(|sector_id| sector_ref(sector_id, labels)),
            responsibles: labels
                .people_of(&run.responsibles)
                .iter()
                .map(ResponsibleData::new)
                .collect(),
            items: run
                .items
                .iter()
                .map(|item| RunItemData {
                    item_id: item.item_id,
                    text: item.text.clone(),
                    checked: item.checked,
                })
                .collect(),
            status: RunStatusData::of(run),
            not_done: run.situation(labels.today()) == RunSituation::NotDone,
            late: run.is_late(),
            concluded_by: run
                .conclusion
                .map(|conclusion| PersonData::new(conclusion.by, labels)),
            concluded_at: run.conclusion.map(|conclusion| conclusion.at),
            caller_is_responsible: labels.me().is_some_and(|me| run.is_responsible(&me)),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineRunBody {
    data: RoutineRunData,
}

impl RoutineRunBody {
    fn new(run: &RoutineRun, labels: &Labels) -> Self {
        Self {
            data: RoutineRunData::new(run, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoutineRunListBody {
    data: Vec<RoutineRunData>,
    meta: PageMeta,
}

impl RoutineRunListBody {
    fn new(runs: &[RoutineRun], meta: PageMeta, labels: &Labels) -> Self {
        Self {
            data: runs
                .iter()
                .map(|run| RoutineRunData::new(run, labels))
                .collect(),
            meta,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConcludeRoutineRunBody {
    /// The `item_id` of each item done; the others stay unchecked.
    checked_item_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RoutineRunListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    routine_id: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    status: Option<RunSituationData>,
    responsible_kind: Option<PersonKindData>,
    responsible_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MyRoutineRunsQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/routine-runs",
    operation_id = "tasks_routine_run_list",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(RoutineRunListQuery),
    responses(
        (status = 200, description = "The runs of the company's routines, the removed ones included, by `day` descending, title, then `id`; `from` and `to` are on `day`; `status` is `pending` (of today), `not_done` (of a past day) or `done`; `responsible_id` as in the list of routines", body = RoutineRunListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `routine:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<RoutineRunListQuery>,
) -> Result<Json<RoutineRunListBody>, UseCaseError> {
    let response = usecases
        .list_routine_runs
        .handle(
            &actor,
            ListRoutineRunsRequest {
                page: query.page,
                per_page: query.per_page,
                routine_id: query.routine_id,
                from: query.from,
                to: query.to,
                situation: query.status.map(Into::into),
                responsible_id: query.responsible_id,
                responsible_employee: query.responsible_kind == Some(PersonKindData::Employee),
            },
        )
        .await?;
    Ok(Json(RoutineRunListBody::new(
        &response.data,
        response.meta,
        &response.labels,
    )))
}

#[utoipa::path(
    get,
    path = "/routine-runs/mine",
    operation_id = "tasks_routine_run_list_mine",
    tag = "tasks",
    security(("session" = [])),
    params(MyRoutineRunsQuery),
    responses(
        (status = 200, description = "Hoje: today's runs, in Brasília, that have the calling user among their responsibles, concluded or not, by title, then `id`", body = RoutineRunListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "An integration key has no runs of its own (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_mine(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(query): ApiQuery<MyRoutineRunsQuery>,
) -> Result<Json<RoutineRunListBody>, UseCaseError> {
    let response = usecases
        .list_my_routine_runs
        .handle(
            &actor,
            ListMyRoutineRunsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(RoutineRunListBody::new(
        &response.data,
        response.meta,
        &response.labels,
    )))
}

#[utoipa::path(
    get,
    path = "/routine-runs/{id}",
    operation_id = "tasks_routine_run_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The run's id")),
    responses(
        (status = 200, description = "The run", body = RoutineRunBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `routine:read`: not its responsible, or one that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `routine:read`, no such run in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<RoutineRunBody>, UseCaseError> {
    let response = usecases
        .get_routine_run
        .handle(&actor, GetRoutineRunRequest { id })
        .await?;
    Ok(Json(RoutineRunBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/routine-runs/{id}/conclude",
    operation_id = "tasks_routine_run_conclude",
    tag = "tasks",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The run's id")),
    request_body = ConcludeRoutineRunBody,
    responses(
        (status = 200, description = "The run, concluded now by the calling user; a past day's run too", body = RoutineRunBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `routine:update`: not its responsible, or one that doesn't exist; or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `routine:update`, no such run in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The run was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "An id that isn't of its items (`invalid`, on `checked_item_ids`), or it was already concluded (`run_concluded`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn conclude(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ConcludeRoutineRunBody>,
) -> Result<Json<RoutineRunBody>, UseCaseError> {
    let response = usecases
        .conclude_routine_run
        .handle(
            &actor,
            ConcludeRoutineRunRequest {
                id,
                checked_item_ids: body.checked_item_ids,
            },
        )
        .await?;
    Ok(Json(RoutineRunBody::new(&response.data, &response.labels)))
}
