mod area;
mod attachment;
mod daily_report;
mod observation;
mod routine;
mod routine_run;
mod sector;
mod task;
mod task_comment;
mod task_file;
mod task_step;
#[cfg(test)]
mod tests;

use std::str::FromStr;
use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch, post};
use chrono::NaiveDate;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::http::error_response;
use shared_kernel::storage::{FileStorage, StagedUploads};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::repositories::traits::observation_repository::{
    ObservationRepository, RecordKind,
};
use crate::application::repositories::traits::unit_of_work::UnitOfWork;
use crate::application::usecases::area::get::GetAreaUseCase;
use crate::application::usecases::area::list::ListAreasUseCase;
use crate::application::usecases::area::register::RegisterAreaUseCase;
use crate::application::usecases::area::remove::RemoveAreaUseCase;
use crate::application::usecases::area::update::UpdateAreaUseCase;
use crate::application::usecases::attachment::get_file::GetAttachmentFileUseCase;
use crate::application::usecases::attachment::remove::RemoveAttachmentUseCase;
use crate::application::usecases::attachment::send::SendAttachmentUseCase;
use crate::application::usecases::attachment::send_staged::SendStagedAttachmentUseCase;
use crate::application::usecases::daily_report::get::GetDailyReportUseCase;
use crate::application::usecases::labels::{Labels, Responsible};
use crate::application::usecases::observation::get::GetObservationUseCase;
use crate::application::usecases::observation::list::ListObservationsUseCase;
use crate::application::usecases::observation::register::RegisterObservationUseCase;
use crate::application::usecases::observation::update::UpdateObservationUseCase;
use crate::application::usecases::people::ListPeopleUseCase;
use crate::application::usecases::routine::get::GetRoutineUseCase;
use crate::application::usecases::routine::list::ListRoutinesUseCase;
use crate::application::usecases::routine::register::RegisterRoutineUseCase;
use crate::application::usecases::routine::remove::RemoveRoutineUseCase;
use crate::application::usecases::routine::update::UpdateRoutineUseCase;
use crate::application::usecases::routine_run::conclude::ConcludeRoutineRunUseCase;
use crate::application::usecases::routine_run::get::GetRoutineRunUseCase;
use crate::application::usecases::routine_run::list::ListRoutineRunsUseCase;
use crate::application::usecases::routine_run::list_mine::ListMyRoutineRunsUseCase;
use crate::application::usecases::sector::get::GetSectorUseCase;
use crate::application::usecases::sector::list::ListSectorsUseCase;
use crate::application::usecases::sector::register::RegisterSectorUseCase;
use crate::application::usecases::sector::remove::RemoveSectorUseCase;
use crate::application::usecases::sector::update::UpdateSectorUseCase;
use crate::application::usecases::task::change_status::ChangeTaskStatusUseCase;
use crate::application::usecases::task::get::GetTaskUseCase;
use crate::application::usecases::task::list::ListTasksUseCase;
use crate::application::usecases::task::list_mine::ListMyTasksUseCase;
use crate::application::usecases::task::notice::GetTaskNoticeUseCase;
use crate::application::usecases::task::register::RegisterTaskUseCase;
use crate::application::usecases::task::seen::MarkTaskSeenUseCase;
use crate::application::usecases::task::summary::SummarizeTasksUseCase;
use crate::application::usecases::task::update::UpdateTaskUseCase;
use crate::application::usecases::task_comment::get::GetTaskCommentUseCase;
use crate::application::usecases::task_comment::register::RegisterTaskCommentUseCase;
use crate::application::usecases::task_comment::timeline::GetTaskTimelineUseCase;
use crate::application::usecases::task_comment::update::UpdateTaskCommentUseCase;
use crate::application::usecases::task_file::attach::AttachTaskFileUseCase;
use crate::application::usecases::task_file::get_file::GetTaskFileUseCase;
use crate::application::usecases::task_file::list::ListTaskFilesUseCase;
use crate::application::usecases::task_file::remove::RemoveTaskFileUseCase;
use crate::application::usecases::task_step::list::ListTaskStepsUseCase;
use crate::application::usecases::task_step::register::RegisterTaskStepUseCase;
use crate::application::usecases::task_step::remove::RemoveTaskStepUseCase;
use crate::application::usecases::task_step::update::UpdateTaskStepUseCase;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::attachment_kind::AttachmentKind;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::recurrence::RecurrenceKind;
use crate::enterprise::value_objects::run_situation::RunSituation;
use crate::enterprise::value_objects::task_file_kind::TaskFileKind;
use crate::enterprise::value_objects::task_situation::TaskSituation;
use crate::enterprise::value_objects::task_status::TaskStatus;
use crate::enterprise::value_objects::timeline_kind::TimelineKind;
use crate::infra::database::area_repository::PgAreaRepository;
use crate::infra::database::observation_repository::PgObservationRepository;
use crate::infra::database::task_comment_repository::PgTaskCommentRepository;
use crate::infra::database::task_file_repository::PgTaskFileRepository;
use crate::infra::database::task_timeline_repository::PgTaskTimelineRepository;
use crate::infra::database::unit_of_work::PgUnitOfWork;
use crate::infra::lookups;

macro_rules! data_enum {
    ($data:ident, $domain:ident, { $($variant:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $data {
            $($variant),+
        }

        impl From<$domain> for $data {
            fn from(value: $domain) -> Self {
                match value {
                    $($domain::$variant => $data::$variant),+
                }
            }
        }

        impl From<$data> for $domain {
            fn from(value: $data) -> Self {
                match value {
                    $($data::$variant => $domain::$variant),+
                }
            }
        }
    };
}

data_enum!(PriorityData, Priority, { High, Medium, Low });
data_enum!(TaskStatusData, TaskStatus, { ToDo, InProgress, Done, Canceled });
data_enum!(TaskSituationData, TaskSituation, { OnSchedule, DueToday, Overdue, OnTime, Late });
data_enum!(ObservationSituationData, ObservationSituation, { Ok, Done, Minor, Moderate, Severe });
data_enum!(RecordKindData, RecordKind, { Inspection, Task, RoutineRun });
data_enum!(AttachmentKindData, AttachmentKind, { Photo, Video });
data_enum!(TaskFileKindData, TaskFileKind, { Excel, Pdf, Photo, Word });
data_enum!(RecurrenceKindData, RecurrenceKind, { Daily, EveryNDays, Weekly });
data_enum!(RunSituationData, RunSituation, { Pending, NotDone, Done });
data_enum!(TimelineKindData, TimelineKind, { Comment, Concluded, Created, FileAdded, FileRemoved, Observation, Status });

#[derive(Debug, Serialize, ToSchema)]
pub struct RefData {
    id: Uuid,
    #[schema(example = "Silos e Armazenagem")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PersonData {
    user_id: Uuid,
    #[schema(required = true, example = "João")]
    name: Option<String>,
    member: bool,
}

impl PersonData {
    fn new(user_id: Uuid, labels: &Labels) -> Self {
        let person = labels.person(user_id);
        Self {
            user_id,
            name: person.name,
            member: person.member,
        }
    }

    fn all(user_ids: &[Uuid], labels: &Labels) -> Vec<Self> {
        user_ids
            .iter()
            .map(|user_id| Self::new(*user_id, labels))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PersonKindData {
    Member,
    Employee,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PersonRefBody {
    kind: PersonKindData,
    id: Uuid,
}

impl From<PersonRefBody> for PersonRef {
    fn from(body: PersonRefBody) -> Self {
        match body.kind {
            PersonKindData::Member => Self::Member(body.id),
            PersonKindData::Employee => Self::Employee(body.id),
        }
    }
}

fn references(bodies: Option<Vec<PersonRefBody>>) -> Option<Vec<PersonRef>> {
    bodies.map(|bodies| bodies.into_iter().map(Into::into).collect())
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResponsibleData {
    kind: PersonKindData,
    id: Uuid,
    /// The member's id; always `null` for an `employee` reference.
    #[schema(required = true)]
    user_id: Option<Uuid>,
    #[schema(required = true, example = "João")]
    name: Option<String>,
    member: bool,
    access: bool,
    /// `active`, `terminated` or `removed`.
    #[schema(example = "active")]
    status: String,
}

impl ResponsibleData {
    fn new(responsible: &Responsible) -> Self {
        Self {
            kind: match responsible.person {
                PersonRef::Member(_) => PersonKindData::Member,
                PersonRef::Employee(_) => PersonKindData::Employee,
            },
            id: responsible.person.id(),
            user_id: responsible.person.user_id(),
            name: responsible.name.clone(),
            member: responsible.member,
            access: responsible.access,
            status: responsible.status.as_str().to_string(),
        }
    }

    fn of(task: &Task, labels: &Labels) -> Vec<Self> {
        labels.responsibles(task).iter().map(Self::new).collect()
    }
}

fn area_ref(area_id: Uuid, labels: &Labels) -> RefData {
    RefData {
        id: area_id,
        name: labels
            .area(area_id)
            .map(|area| area.name().to_string())
            .unwrap_or_default(),
    }
}

fn sector_ref(sector_id: Uuid, labels: &Labels) -> RefData {
    RefData {
        id: sector_id,
        name: labels
            .sector(sector_id)
            .map(|sector| sector.name().to_string())
            .unwrap_or_default(),
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpenedTaskData {
    id: Uuid,
    number: i64,
    title: String,
    status: TaskStatusData,
    #[schema(required = true)]
    situation: Option<TaskSituationData>,
    responsibles: Vec<ResponsibleData>,
    #[schema(required = true)]
    deadline: Option<NaiveDate>,
    #[schema(required = true)]
    caller_is_responsible: bool,
}

impl OpenedTaskData {
    fn new(task: &Task, labels: &Labels) -> Self {
        Self {
            id: task.id(),
            number: task.number(),
            title: task.title().to_string(),
            status: task.status().into(),
            situation: task
                .reading(labels.today())
                .map(|reading| reading.situation.into()),
            responsibles: ResponsibleData::of(task, labels),
            deadline: task.deadline(),
            caller_is_responsible: labels.caller_is_responsible(task),
        }
    }
}

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn created_or(replayed: bool) -> StatusCode {
    if replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    }
}

fn bad_query() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "bad_request",
        "Requisição inválida.",
    )
}

fn parsed<T: FromStr>(value: &str) -> Option<T> {
    value.parse().ok()
}

fn parsed_enum<T: DeserializeOwned>(value: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(value.to_string())).ok()
}

struct UseCases {
    register_area: RegisterAreaUseCase,
    list_areas: ListAreasUseCase,
    get_area: GetAreaUseCase,
    update_area: UpdateAreaUseCase,
    remove_area: RemoveAreaUseCase,
    register_sector: RegisterSectorUseCase,
    list_sectors: ListSectorsUseCase,
    get_sector: GetSectorUseCase,
    update_sector: UpdateSectorUseCase,
    remove_sector: RemoveSectorUseCase,
    register_task: RegisterTaskUseCase,
    list_tasks: ListTasksUseCase,
    list_my_tasks: ListMyTasksUseCase,
    get_task_notice: GetTaskNoticeUseCase,
    mark_task_seen: MarkTaskSeenUseCase,
    list_people: ListPeopleUseCase,
    summarize_tasks: SummarizeTasksUseCase,
    get_task: GetTaskUseCase,
    update_task: UpdateTaskUseCase,
    change_task_status: ChangeTaskStatusUseCase,
    get_task_timeline: GetTaskTimelineUseCase,
    get_task_comment: GetTaskCommentUseCase,
    register_task_comment: RegisterTaskCommentUseCase,
    update_task_comment: UpdateTaskCommentUseCase,
    list_task_steps: ListTaskStepsUseCase,
    register_task_step: RegisterTaskStepUseCase,
    update_task_step: UpdateTaskStepUseCase,
    remove_task_step: RemoveTaskStepUseCase,
    list_task_files: ListTaskFilesUseCase,
    attach_task_file: AttachTaskFileUseCase,
    get_task_file: GetTaskFileUseCase,
    remove_task_file: RemoveTaskFileUseCase,
    register_observation: RegisterObservationUseCase,
    list_observations: ListObservationsUseCase,
    get_observation: GetObservationUseCase,
    update_observation: UpdateObservationUseCase,
    send_attachment: SendAttachmentUseCase,
    send_staged_attachment: SendStagedAttachmentUseCase,
    get_attachment_file: GetAttachmentFileUseCase,
    remove_attachment: RemoveAttachmentUseCase,
    register_routine: RegisterRoutineUseCase,
    list_routines: ListRoutinesUseCase,
    get_routine: GetRoutineUseCase,
    update_routine: UpdateRoutineUseCase,
    remove_routine: RemoveRoutineUseCase,
    list_routine_runs: ListRoutineRunsUseCase,
    list_my_routine_runs: ListMyRoutineRunsUseCase,
    get_routine_run: GetRoutineRunUseCase,
    conclude_routine_run: ConcludeRoutineRunUseCase,
    get_daily_report: GetDailyReportUseCase,
}

type TasksState = axum::extract::State<Arc<UseCases>>;

pub fn router(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
    members: Arc<dyn MemberDirectory>,
    employees: Arc<dyn EmployeeDirectory>,
    uploads: Arc<dyn StagedUploads>,
) -> Router {
    let lookups = lookups(&pool, members, employees);
    let areas = Arc::new(PgAreaRepository::new(pool.clone()));
    let observations: Arc<dyn ObservationRepository> =
        Arc::new(PgObservationRepository::new(pool.clone()));
    let comments = Arc::new(PgTaskCommentRepository::new(pool.clone()));
    let timeline = Arc::new(PgTaskTimelineRepository::new(pool.clone()));
    let files = Arc::new(PgTaskFileRepository::new(pool.clone()));
    let unit_of_work: Arc<dyn UnitOfWork> = Arc::new(PgUnitOfWork::new(pool));
    let send_attachment =
        SendAttachmentUseCase::new(lookups.clone(), observations.clone(), file_storage.clone());

    let usecases = UseCases {
        register_area: RegisterAreaUseCase::new(areas.clone(), unit_of_work.clone()),
        list_areas: ListAreasUseCase::new(areas.clone()),
        get_area: GetAreaUseCase::new(areas.clone()),
        update_area: UpdateAreaUseCase::new(areas.clone(), unit_of_work.clone()),
        remove_area: RemoveAreaUseCase::new(areas, lookups.sectors.clone(), unit_of_work.clone()),
        register_sector: RegisterSectorUseCase::new(lookups.clone(), unit_of_work.clone()),
        list_sectors: ListSectorsUseCase::new(lookups.clone()),
        get_sector: GetSectorUseCase::new(lookups.clone()),
        update_sector: UpdateSectorUseCase::new(lookups.clone(), unit_of_work.clone()),
        remove_sector: RemoveSectorUseCase::new(lookups.clone(), unit_of_work.clone()),
        register_task: RegisterTaskUseCase::new(lookups.clone(), unit_of_work.clone()),
        list_tasks: ListTasksUseCase::new(lookups.clone()),
        list_my_tasks: ListMyTasksUseCase::new(lookups.clone()),
        get_task_notice: GetTaskNoticeUseCase::new(lookups.clone()),
        mark_task_seen: MarkTaskSeenUseCase::new(lookups.clone()),
        list_people: ListPeopleUseCase::new(lookups.clone()),
        summarize_tasks: SummarizeTasksUseCase::new(lookups.clone()),
        get_task: GetTaskUseCase::new(lookups.clone()),
        update_task: UpdateTaskUseCase::new(lookups.clone(), unit_of_work.clone()),
        change_task_status: ChangeTaskStatusUseCase::new(lookups.clone(), unit_of_work.clone()),
        get_task_timeline: GetTaskTimelineUseCase::new(lookups.clone(), timeline),
        get_task_comment: GetTaskCommentUseCase::new(lookups.clone(), comments.clone()),
        register_task_comment: RegisterTaskCommentUseCase::new(lookups.clone(), comments.clone()),
        update_task_comment: UpdateTaskCommentUseCase::new(lookups.clone(), comments),
        list_task_steps: ListTaskStepsUseCase::new(lookups.clone()),
        register_task_step: RegisterTaskStepUseCase::new(lookups.clone()),
        update_task_step: UpdateTaskStepUseCase::new(lookups.clone()),
        remove_task_step: RemoveTaskStepUseCase::new(lookups.clone()),
        list_task_files: ListTaskFilesUseCase::new(lookups.clone(), files.clone()),
        attach_task_file: AttachTaskFileUseCase::new(
            lookups.clone(),
            files.clone(),
            file_storage.clone(),
            uploads.clone(),
        ),
        get_task_file: GetTaskFileUseCase::new(
            lookups.clone(),
            files.clone(),
            file_storage.clone(),
        ),
        remove_task_file: RemoveTaskFileUseCase::new(lookups.clone(), files, file_storage.clone()),
        register_observation: RegisterObservationUseCase::new(
            lookups.clone(),
            unit_of_work.clone(),
            observations.clone(),
        ),
        list_observations: ListObservationsUseCase::new(lookups.clone(), observations.clone()),
        get_observation: GetObservationUseCase::new(lookups.clone(), observations.clone()),
        update_observation: UpdateObservationUseCase::new(
            lookups.clone(),
            observations.clone(),
            unit_of_work.clone(),
        ),
        send_staged_attachment: SendStagedAttachmentUseCase::new(send_attachment.clone(), uploads),
        send_attachment,
        get_attachment_file: GetAttachmentFileUseCase::new(
            lookups.clone(),
            observations.clone(),
            file_storage.clone(),
        ),
        remove_attachment: RemoveAttachmentUseCase::new(lookups.clone(), file_storage),
        register_routine: RegisterRoutineUseCase::new(lookups.clone(), unit_of_work.clone()),
        list_routines: ListRoutinesUseCase::new(lookups.clone()),
        get_routine: GetRoutineUseCase::new(lookups.clone()),
        update_routine: UpdateRoutineUseCase::new(lookups.clone(), unit_of_work.clone()),
        remove_routine: RemoveRoutineUseCase::new(lookups.clone(), unit_of_work.clone()),
        list_routine_runs: ListRoutineRunsUseCase::new(lookups.clone()),
        list_my_routine_runs: ListMyRoutineRunsUseCase::new(lookups.clone()),
        get_routine_run: GetRoutineRunUseCase::new(lookups.clone()),
        conclude_routine_run: ConcludeRoutineRunUseCase::new(lookups.clone(), unit_of_work),
        get_daily_report: GetDailyReportUseCase::new(lookups, observations),
    };

    Router::new()
        .route("/areas", post(area::register).get(area::list))
        .route(
            "/areas/{id}",
            get(area::get).patch(area::update).delete(area::remove),
        )
        .route("/sectors", post(sector::register).get(sector::list))
        .route(
            "/sectors/{id}",
            get(sector::get)
                .patch(sector::update)
                .delete(sector::remove),
        )
        .route("/tasks", post(task::register).get(task::list))
        .route("/tasks/mine", get(task::list_mine))
        .route("/tasks/mine/notice", get(task::notice))
        .route("/tasks/summary", get(task::summary))
        .route("/tasks/people", get(task::people))
        .route("/tasks/{id}", get(task::get).patch(task::update))
        .route("/tasks/{id}/status", post(task::change_status))
        .route("/tasks/{id}/seen", post(task::seen))
        .route("/tasks/{id}/timeline", get(task_comment::timeline))
        .route("/tasks/{id}/comments", post(task_comment::register))
        .route(
            "/tasks/{id}/comments/{comment_id}",
            get(task_comment::get).patch(task_comment::update),
        )
        .route(
            "/tasks/{id}/steps",
            get(task_step::list).post(task_step::register),
        )
        .route(
            "/tasks/{id}/steps/{step_id}",
            patch(task_step::update).delete(task_step::remove),
        )
        .route(
            "/tasks/{id}/files",
            get(task_file::list).post(task_file::send),
        )
        .route(
            "/tasks/{id}/files/{file_id}",
            get(task_file::file).delete(task_file::remove),
        )
        .route(
            "/tasks/{id}/files/{file_id}/preview",
            get(task_file::preview),
        )
        .route(
            "/observations",
            post(observation::register).get(observation::list),
        )
        .route(
            "/observations/{id}",
            get(observation::get).patch(observation::update),
        )
        .route(
            "/observations/{id}/attachments",
            post(attachment::send).layer(DefaultBodyLimit::max(attachment::BODY_LIMIT)),
        )
        .route(
            "/observations/{id}/attachments/{attachment_id}",
            get(attachment::file).delete(attachment::remove),
        )
        .route(
            "/observations/{id}/attachments/{attachment_id}/preview",
            get(attachment::preview),
        )
        .route("/routines", post(routine::register).get(routine::list))
        .route(
            "/routines/{id}",
            get(routine::get)
                .patch(routine::update)
                .delete(routine::remove),
        )
        .route("/routine-runs", get(routine_run::list))
        .route("/routine-runs/mine", get(routine_run::list_mine))
        .route("/routine-runs/{id}", get(routine_run::get))
        .route("/routine-runs/{id}/conclude", post(routine_run::conclude))
        .route("/daily-reports/{date}", get(daily_report::get))
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        area::register,
        area::list,
        area::get,
        area::update,
        area::remove,
        sector::register,
        sector::list,
        sector::get,
        sector::update,
        sector::remove,
        task::register,
        task::list,
        task::list_mine,
        task::notice,
        task::summary,
        task::people,
        task::get,
        task::update,
        task::change_status,
        task::seen,
        task_comment::timeline,
        task_comment::get,
        task_comment::register,
        task_comment::update,
        task_step::list,
        task_step::register,
        task_step::update,
        task_step::remove,
        task_file::list,
        task_file::send,
        task_file::file,
        task_file::preview,
        task_file::remove,
        observation::register,
        observation::list,
        observation::get,
        observation::update,
        attachment::send,
        attachment::file,
        attachment::preview,
        attachment::remove,
        routine::register,
        routine::list,
        routine::get,
        routine::update,
        routine::remove,
        routine_run::list,
        routine_run::list_mine,
        routine_run::get,
        routine_run::conclude,
        daily_report::get,
    ),
    components(schemas(
        PriorityData,
        TaskStatusData,
        TaskSituationData,
        ObservationSituationData,
        RecordKindData,
        AttachmentKindData,
        RefData,
        PersonData,
        PersonKindData,
        PersonRefBody,
        ResponsibleData,
        OpenedTaskData,
        task::PeopleBody,
        task::PickablePersonData,
        area::RegisterAreaBody,
        area::UpdateAreaBody,
        area::AreaData,
        area::AreaBody,
        area::AreaListBody,
        sector::RegisterSectorBody,
        sector::UpdateSectorBody,
        sector::SectorData,
        sector::SectorBody,
        sector::SectorListBody,
        task::RegisterTaskBody,
        task::UpdateTaskBody,
        task::ChangeTaskStatusBody,
        task::TaskOriginData,
        task::TaskData,
        task::TaskBody,
        task::TaskListBody,
        task::TaskNoticeData,
        task::TaskNoticeBody,
        task::FiguresData,
        task::ResponsibleFiguresData,
        task::AreaFiguresData,
        task::TaskSummaryData,
        task::TaskSummaryBody,
        task_comment::RegisterTaskCommentBody,
        task_comment::UpdateTaskCommentBody,
        TimelineKindData,
        task_comment::TimelineCommentData,
        task_comment::TimelineAttachmentData,
        task_comment::TimelineOpenedTaskData,
        task_comment::TimelineObservationData,
        task_comment::TimelineStatusData,
        task_comment::TimelineFileData,
        task_comment::TimelineEntryData,
        task_comment::TaskCommentData,
        task_comment::TaskCommentBody,
        task_comment::TaskTimelineBody,
        TaskFileKindData,
        task_file::AttachTaskFileBody,
        task_file::TaskFileData,
        task_file::TaskFileBody,
        task_file::TaskFileListBody,
        task_step::RegisterTaskStepBody,
        task_step::UpdateTaskStepBody,
        task_step::TaskStepData,
        task_step::TaskStepListBody,
        observation::ActionBody,
        observation::RegisterObservationBody,
        observation::UpdateObservationBody,
        observation::RecordOfData,
        observation::ObservationSectorData,
        observation::ObservationData,
        observation::ObservationBody,
        observation::ObservationListBody,
        attachment::AttachmentData,
        attachment::AttachmentBody,
        attachment::SendAttachmentForm,
        RecurrenceKindData,
        routine::RecurrenceBody,
        routine::RecurrenceData,
        routine::RoutineItemBody,
        routine::RoutineItemData,
        routine::RegisterRoutineBody,
        routine::UpdateRoutineBody,
        routine::RoutineData,
        routine::RoutineBody,
        routine::RoutineListBody,
        routine_run::RunStatusData,
        RunSituationData,
        routine_run::RunItemData,
        routine_run::RoutineRunData,
        routine_run::RoutineRunBody,
        routine_run::RoutineRunListBody,
        routine_run::ConcludeRoutineRunBody,
        daily_report::ReportRecordData,
        daily_report::ReportRoutineData,
        daily_report::ReportObservationData,
        daily_report::ReportPointData,
        daily_report::ReportSectorData,
        daily_report::ReportAreaData,
        daily_report::NotVisitedData,
        daily_report::DailyReportData,
        daily_report::DailyReportBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "tasks", description = "Areas, sectors, tasks, routines, observations with their photos and videos, and the day's inspection report"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}
