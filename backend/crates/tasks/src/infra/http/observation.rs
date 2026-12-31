use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::attachment::AttachmentData;
use super::{
    ObservationSituationData, OpenedTaskData, PersonData, PersonRefBody, PriorityData,
    RecordKindData, RefData, TasksState, area_ref, bad_query, created_or, parsed, parsed_enum,
    present, references,
};
use crate::application::usecases::labels::Labels;
use crate::application::usecases::observation::ActionRequest;
use crate::application::usecases::observation::get::GetObservationRequest;
use crate::application::usecases::observation::list::ListObservationsRequest;
use crate::application::usecases::observation::register::RegisterObservationRequest;
use crate::application::usecases::observation::update::UpdateObservationRequest;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::value_objects::record_of::RecordOf;

#[derive(Debug, Deserialize, ToSchema)]
pub struct ActionBody {
    #[serde(default)]
    #[schema(example = "Fixar a escada")]
    title: String,
    responsibles: Option<Vec<PersonRefBody>>,
    responsible_ids: Option<Vec<Uuid>>,
    deadline: Option<NaiveDate>,
    priority: Option<PriorityData>,
}

impl From<ActionBody> for ActionRequest {
    fn from(body: ActionBody) -> Self {
        Self {
            title: body.title,
            responsibles: references(body.responsibles),
            responsible_ids: body.responsible_ids,
            deadline: body.deadline,
            priority: body.priority.map(Into::into),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterObservationBody {
    date: Option<NaiveDate>,
    task_id: Option<Uuid>,
    routine_run_id: Option<Uuid>,
    sector_id: Option<Uuid>,
    #[schema(example = "telhado")]
    point: Option<String>,
    #[serde(default)]
    #[schema(example = "Goteira sobre os sacos de adubo")]
    text: String,
    situation: Option<ObservationSituationData>,
    action: Option<ActionBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateObservationBody {
    date: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    sector_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    point: Option<Option<String>>,
    text: Option<String>,
    situation: Option<ObservationSituationData>,
    action: Option<ActionBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecordOfData {
    kind: RecordKindData,
    #[schema(required = true)]
    id: Option<Uuid>,
}

impl From<RecordOf> for RecordOfData {
    fn from(record_of: RecordOf) -> Self {
        match record_of {
            RecordOf::Inspection => Self {
                kind: RecordKindData::Inspection,
                id: None,
            },
            RecordOf::Task(id) => Self {
                kind: RecordKindData::Task,
                id: Some(id),
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ObservationSectorData {
    id: Uuid,
    #[schema(example = "Barracão")]
    name: String,
    area: RefData,
}

impl ObservationSectorData {
    pub(super) fn new(sector_id: Uuid, labels: &Labels) -> Self {
        let sector = labels.sector(sector_id);
        Self {
            id: sector_id,
            name: sector
                .map(|sector| sector.name().to_string())
                .unwrap_or_default(),
            area: sector.map_or(
                RefData {
                    id: Uuid::nil(),
                    name: String::new(),
                },
                |sector| area_ref(sector.area_id(), labels),
            ),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ObservationData {
    id: Uuid,
    date: NaiveDate,
    record_of: RecordOfData,
    #[schema(required = true)]
    sector: Option<ObservationSectorData>,
    #[schema(required = true)]
    point: Option<String>,
    text: String,
    situation: ObservationSituationData,
    author: PersonData,
    #[schema(required = true)]
    opened_task: Option<OpenedTaskData>,
    attachments: Vec<AttachmentData>,
    created_at: DateTime<Utc>,
}

impl ObservationData {
    fn new(observation: &Observation, labels: &Labels) -> Self {
        Self {
            id: observation.id(),
            date: observation.date(),
            record_of: observation.record_of().into(),
            sector: observation
                .sector_id()
                .map(|sector_id| ObservationSectorData::new(sector_id, labels)),
            point: observation.point().map(str::to_string),
            text: observation.text().to_string(),
            situation: observation.situation().into(),
            author: PersonData::new(observation.author_id(), labels),
            opened_task: labels
                .opened_by(observation.id())
                .map(|task| OpenedTaskData::new(task, labels)),
            attachments: AttachmentData::of(observation.id(), labels),
            created_at: observation.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ObservationBody {
    data: ObservationData,
}

impl ObservationBody {
    fn new(observation: &Observation, labels: &Labels) -> Self {
        Self {
            data: ObservationData::new(observation, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ObservationListBody {
    data: Vec<ObservationData>,
    meta: PageMeta,
}

#[derive(Debug, Default, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ObservationListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    area_id: Option<Uuid>,
    sector_id: Option<Uuid>,
    #[param(explode, style = Form)]
    situation: Option<Vec<ObservationSituationData>>,
    author_id: Option<Uuid>,
    task_id: Option<Uuid>,
    routine_run_id: Option<Uuid>,
    record_of: Option<RecordKindData>,
}

impl ObservationListQuery {
    fn from_pairs(pairs: Vec<(String, String)>) -> Option<Self> {
        let mut query = Self::default();
        for (key, value) in pairs {
            match key.as_str() {
                "page" => query.page = Some(parsed(&value)?),
                "per_page" => query.per_page = Some(parsed(&value)?),
                "from" => query.from = Some(parsed(&value)?),
                "to" => query.to = Some(parsed(&value)?),
                "area_id" => query.area_id = Some(parsed(&value)?),
                "sector_id" => query.sector_id = Some(parsed(&value)?),
                "situation" => query
                    .situation
                    .get_or_insert_with(Vec::new)
                    .push(parsed_enum(&value)?),
                "author_id" => query.author_id = Some(parsed(&value)?),
                "task_id" => query.task_id = Some(parsed(&value)?),
                "routine_run_id" => query.routine_run_id = Some(parsed(&value)?),
                "record_of" => query.record_of = Some(parsed_enum(&value)?),
                _ => {}
            }
        }
        Some(query)
    }
}

fn no_observations(
    actor: &Actor,
    query: &ObservationListQuery,
) -> Result<Json<ObservationListBody>, UseCaseError> {
    actor.require("observation:read")?;
    let page = PageRequest::new(query.page, query.per_page)?;
    Ok(Json(ObservationListBody {
        data: Vec::new(),
        meta: PageMeta::new(&page, 0),
    }))
}

#[utoipa::path(
    post,
    path = "/observations",
    operation_id = "tasks_observation_register",
    tag = "tasks",
    security(("session" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per observation, sent again with every retry of the same request. For 7 days, the same key and body answer the observation the first request saved, and save nothing")),
    request_body(
        content = RegisterObservationBody,
        description = "Without `task_id` or `routine_run_id`, an inspection of `sector_id`; with one of them, an observation recorded on the task or the run (its sector by default). `date` is today in Brasília when not sent. `action` opens a task in the same request: only for `minor`, `moderate`, or `severe`, and required for `severe`; its responsibles default to the sector's caretakers and its priority to the situation's"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the observation the first request saved, as it is now; nothing is saved", body = ObservationBody),
        (status = 201, description = "The observation, authored by the calling user, with the task it opened", body = ObservationBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `observation:create` and, on a task or a run, not its responsible, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such task, run or sector in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another task took the number at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): no text, no situation, a future date, both `task_id` and `routine_run_id`, an inspection or a run without sector, a removed sector, or an action not allowed or incomplete (`action`, `action.title`, `action.responsibles` — also when no responsible is sent and the sector has no active caretaker — or `action.responsible_ids`); the `Idempotency-Key` was already used in another request (`idempotency_key_reused`)", body = ErrorBody),
        (status = 429, description = "More than 120 observations registered by this user in 10 minutes (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): TasksState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterObservationBody>,
) -> Result<(StatusCode, Json<ObservationBody>), UseCaseError> {
    if body.routine_run_id.is_some() {
        actor.require("observation:create")?;
        return Err(UseCaseError::NotFound("routine_run"));
    }
    let response = usecases
        .register_observation
        .handle(
            &actor,
            RegisterObservationRequest {
                date: body.date,
                task_id: body.task_id,
                sector_id: body.sector_id,
                point: body.point,
                text: body.text,
                situation: body.situation.map(Into::into),
                action: body.action.map(Into::into),
                retry,
            },
        )
        .await?;
    Ok((
        created_or(response.replayed),
        Json(ObservationBody::new(&response.data, &response.labels)),
    ))
}

#[utoipa::path(
    get,
    path = "/observations",
    operation_id = "tasks_observation_list",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(ObservationListQuery),
    responses(
        (status = 200, description = "The company's observations by `date`, `created_at`, and `id`, descending; `situation` repeats; `area_id` is the sector's current area (the task's area without a sector)", body = ObservationListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `observation:read`, and with `task_id`, unable to get that task, or with `routine_run_id`, not its responsible (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `task:read` and `task_id` but without `observation:read`, no such task (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
#[allow(clippy::result_large_err)]
pub async fn list(
    State(usecases): TasksState,
    actor: Actor,
    ApiQuery(pairs): ApiQuery<Vec<(String, String)>>,
) -> Result<Json<ObservationListBody>, Response> {
    let query = ObservationListQuery::from_pairs(pairs).ok_or_else(bad_query)?;
    if query.routine_run_id.is_some() {
        return no_observations(&actor, &query).map_err(IntoResponse::into_response);
    }
    let response = usecases
        .list_observations
        .handle(
            &actor,
            ListObservationsRequest {
                page: query.page,
                per_page: query.per_page,
                from: query.from,
                to: query.to,
                area_id: query.area_id,
                sector_id: query.sector_id,
                situations: query
                    .situation
                    .unwrap_or_default()
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                author_id: query.author_id,
                task_id: query.task_id,
                record_of: query.record_of.map(Into::into),
            },
        )
        .await
        .map_err(IntoResponse::into_response)?;
    Ok(Json(ObservationListBody {
        data: response
            .data
            .iter()
            .map(|observation| ObservationData::new(observation, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/observations/{id}",
    operation_id = "tasks_observation_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The observation's id")),
    responses(
        (status = 200, description = "The observation, with the task it opened as it is now", body = ObservationBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `observation:read`: not its author, able to get its task nor responsible of its run, or one that doesn't exist (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With `observation:read`, no such observation in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ObservationBody>, UseCaseError> {
    let response = usecases
        .get_observation
        .handle(&actor, GetObservationRequest { id })
        .await?;
    Ok(Json(ObservationBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    patch,
    path = "/observations/{id}",
    operation_id = "tasks_observation_update",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The observation's id")),
    request_body(
        content = UpdateObservationBody,
        description = "Only the fields that change; `null` clears `point` and, on a task, `sector_id`; `action` opens its task when it hasn't opened one; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The observation with the changes; changing its situation doesn't change the task it opened", body = ObservationBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `observation:update`, also for its author (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such observation or sector in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The observation was changed, or another task took the number, at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), including an action on one that already opened a task", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateObservationBody>,
) -> Result<Json<ObservationBody>, UseCaseError> {
    let response = usecases
        .update_observation
        .handle(
            &actor,
            UpdateObservationRequest {
                id,
                date: body.date,
                sector_id: body.sector_id,
                point: body.point,
                text: body.text,
                situation: body.situation.map(Into::into),
                action: body.action.map(Into::into),
            },
        )
        .await?;
    Ok(Json(ObservationBody::new(&response.data, &response.labels)))
}
