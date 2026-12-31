use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use shared_kernel::http::{ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::attachment::AttachmentData;
use super::routine_run::RunStatusData;
use super::{
    ObservationSituationData, OpenedTaskData, PersonData, RecordKindData, RefData, ResponsibleData,
    TasksState, area_ref, sector_ref,
};
use crate::application::usecases::daily_report::get::{
    DailyReport, GetDailyReportRequest, NotVisited, ReportArea, ReportPoint, ReportSector,
};
use crate::application::usecases::labels::Labels;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::run_situation::RunSituation;

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportRecordData {
    kind: RecordKindData,
    #[schema(required = true)]
    id: Option<Uuid>,
    #[schema(required = true, example = 7)]
    task_number: Option<i64>,
    #[schema(required = true, example = "Tratar as galinhas")]
    routine_title: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportObservationData {
    id: Uuid,
    situation: ObservationSituationData,
    text: String,
    author: PersonData,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    opened_task: Option<OpenedTaskData>,
    attachments: Vec<AttachmentData>,
    record_of: ReportRecordData,
}

impl ReportObservationData {
    fn new(observation: &Observation, labels: &Labels) -> Self {
        let record_of = match observation.record_of() {
            RecordOf::Inspection => ReportRecordData {
                kind: RecordKindData::Inspection,
                id: None,
                task_number: None,
                routine_title: None,
            },
            RecordOf::Task(task_id) => ReportRecordData {
                kind: RecordKindData::Task,
                id: Some(task_id),
                task_number: labels.task(task_id).map(|task| task.number()),
                routine_title: None,
            },
            RecordOf::RoutineRun(run_id) => ReportRecordData {
                kind: RecordKindData::RoutineRun,
                id: Some(run_id),
                task_number: None,
                routine_title: labels.run(run_id).map(|run| run.title.clone()),
            },
        };
        Self {
            id: observation.id(),
            situation: observation.situation().into(),
            text: observation.text().to_string(),
            author: PersonData::new(observation.author_id(), labels),
            created_at: observation.created_at(),
            opened_task: labels
                .opened_by(observation.id())
                .map(|task| OpenedTaskData::new(task, labels)),
            attachments: AttachmentData::of(observation.id(), labels),
            record_of,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportPointData {
    #[schema(required = true, example = "telhado")]
    point: Option<String>,
    observations: Vec<ReportObservationData>,
}

impl ReportPointData {
    fn new(point: &ReportPoint, labels: &Labels) -> Self {
        Self {
            point: point.point.clone(),
            observations: point
                .observations
                .iter()
                .map(|observation| ReportObservationData::new(observation, labels))
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportSectorData {
    id: Uuid,
    #[schema(example = "Barracão")]
    name: String,
    #[schema(example = 3.5)]
    score: f64,
    points: Vec<ReportPointData>,
}

impl ReportSectorData {
    fn new(sector: &ReportSector, labels: &Labels) -> Self {
        Self {
            id: sector.sector_id,
            name: sector_ref(sector.sector_id, labels).name,
            score: sector.score.value(),
            points: sector
                .points
                .iter()
                .map(|point| ReportPointData::new(point, labels))
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportAreaData {
    id: Uuid,
    #[schema(example = "Barracão")]
    name: String,
    sectors: Vec<ReportSectorData>,
}

impl ReportAreaData {
    fn new(area: &ReportArea, labels: &Labels) -> Self {
        Self {
            id: area.area_id,
            name: area_ref(area.area_id, labels).name,
            sectors: area
                .sectors
                .iter()
                .map(|sector| ReportSectorData::new(sector, labels))
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotVisitedData {
    sector: RefData,
    area: RefData,
    #[schema(required = true)]
    last_observed_on: Option<NaiveDate>,
}

impl NotVisitedData {
    fn new(item: &NotVisited, labels: &Labels) -> Self {
        let area_id = labels
            .sector(item.sector_id)
            .map(|sector| sector.area_id())
            .unwrap_or_default();
        Self {
            sector: sector_ref(item.sector_id, labels),
            area: area_ref(area_id, labels),
            last_observed_on: item.last_observed_on,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReportRoutineData {
    run_id: Uuid,
    #[schema(example = "Tratar as galinhas")]
    title: String,
    responsibles: Vec<ResponsibleData>,
    status: RunStatusData,
    /// Não feita: still pending after its day.
    not_done: bool,
    /// Concluded after its day.
    late: bool,
    #[schema(required = true)]
    concluded_at: Option<DateTime<Utc>>,
    /// The items left unchecked when it was concluded; empty while it is pending.
    unchecked_items: Vec<String>,
}

impl ReportRoutineData {
    fn new(run: &RoutineRun, labels: &Labels) -> Self {
        Self {
            run_id: run.id,
            title: run.title.clone(),
            responsibles: labels
                .people_of(&run.responsibles)
                .iter()
                .map(ResponsibleData::new)
                .collect(),
            status: RunStatusData::of(run),
            not_done: run.situation(labels.today()) == RunSituation::NotDone,
            late: run.is_late(),
            concluded_at: run.conclusion.map(|conclusion| conclusion.at),
            unchecked_items: run
                .items
                .iter()
                .filter(|item| run.conclusion.is_some() && !item.checked)
                .map(|item| item.text.clone())
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DailyReportData {
    date: NaiveDate,
    inspected_by: Vec<PersonData>,
    areas: Vec<ReportAreaData>,
    not_visited: Vec<NotVisitedData>,
    /// The day's runs still pending, concluded after it, or with items left unchecked, by title.
    routines: Vec<ReportRoutineData>,
}

impl DailyReportData {
    fn new(report: &DailyReport, labels: &Labels) -> Self {
        Self {
            date: report.date,
            inspected_by: PersonData::all(&report.inspected_by, labels),
            areas: report
                .areas
                .iter()
                .map(|area| ReportAreaData::new(area, labels))
                .collect(),
            not_visited: report
                .not_visited
                .iter()
                .map(|item| NotVisitedData::new(item, labels))
                .collect(),
            routines: report
                .routines
                .iter()
                .map(|run| ReportRoutineData::new(run, labels))
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DailyReportBody {
    data: DailyReportData,
}

#[utoipa::path(
    get,
    path = "/daily-reports/{date}",
    operation_id = "tasks_daily_report_get",
    tag = "tasks",
    security(("session" = []), ("integration_key" = [])),
    params(("date" = NaiveDate, Path, description = "The day, `AAAA-MM-DD`")),
    responses(
        (status = 200, description = "The day's report: who recorded observations with a sector that day, each area (by name) with its sectors observed that day (by name, under their current area), each with its score (one decimal, from 1 to 5) and its observations grouped by point (without a point first), falta visitar with each sector's last observation (`null` when never), and the day's routine runs not done, done late, or with items left unchecked", body = DailyReportBody),
        (status = 400, description = "Malformed date (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `observation:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A date after today (`invalid`, on `date`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): TasksState,
    actor: Actor,
    ApiPath(date): ApiPath<NaiveDate>,
) -> Result<Json<DailyReportBody>, UseCaseError> {
    let response = usecases
        .get_daily_report
        .handle(&actor, GetDailyReportRequest { date })
        .await?;
    Ok(Json(DailyReportBody {
        data: DailyReportData::new(&response.data, &response.labels),
    }))
}
