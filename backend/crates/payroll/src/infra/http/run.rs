use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{PayrollState, UseCases};
use crate::application::repositories::traits::run_repository::{RunCounts, RunSummary};
use crate::application::usecases::employee_names::EmployeeNames;
use crate::application::usecases::run::correct::CorrectRunRequest;
use crate::application::usecases::run::diff::DiffRunVersionsRequest;
use crate::application::usecases::run::draft_defaults::GetDraftDefaultsRequest;
use crate::application::usecases::run::get::{GetRunRequest, GetRunResponse};
use crate::application::usecases::run::list::ListRunsRequest;
use crate::application::usecases::run::record::RecordRunRequest;
use crate::application::usecases::run::reverse::ReverseRunRequest;
use crate::application::usecases::run::{
    ReportedTotalsInput, RubricLineInput, RunDetail, RunEmployeeInput,
};
use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run::{RunWarning, Totals};
use crate::enterprise::entities::run_document::RunDocument;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, ToSchema)]
pub struct TotalsData {
    #[schema(example = 1_514_970)]
    earnings: i64,
    #[schema(example = 195_249)]
    deductions: i64,
    #[schema(example = 1_319_721)]
    net: i64,
}

impl From<Totals> for TotalsData {
    fn from(totals: Totals) -> Self {
        Self {
            earnings: totals.earnings,
            deductions: totals.deductions,
            net: totals.net,
        }
    }
}

impl TotalsData {
    pub fn input(self) -> ReportedTotalsInput {
        ReportedTotalsInput {
            earnings: self.earnings,
            deductions: self.deductions,
            net: self.net,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RubricLineBody {
    rubric_id: Uuid,
    #[schema(example = 30000)]
    reference: Option<i64>,
    #[schema(example = 290_000)]
    amount: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RunEmployeeBody {
    employee_id: Uuid,
    #[serde(deserialize_with = "nullable")]
    #[schema(required = true, example = "Tratorista")]
    job_title: Option<String>,
    base_salary: i64,
    #[schema(example = 22000)]
    monthly_hours: i32,
    inss_base: i64,
    fgts_base: i64,
    fgts_amount: i64,
    irrf_base: i64,
    lines: Vec<RubricLineBody>,
}

fn nullable<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(deserializer)
}

impl RunEmployeeBody {
    fn input(self) -> RunEmployeeInput {
        RunEmployeeInput {
            employee_id: self.employee_id,
            job_title: self.job_title,
            base_salary: self.base_salary,
            monthly_hours: self.monthly_hours,
            inss_base: self.inss_base,
            fgts_base: self.fgts_base,
            fgts_amount: self.fgts_amount,
            irrf_base: self.irrf_base,
            lines: self
                .lines
                .into_iter()
                .map(|line| RubricLineInput {
                    rubric_id: line.rubric_id,
                    reference: line.reference,
                    amount: line.amount,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordRunBody {
    #[schema(example = "2026-10-01")]
    competence: NaiveDate,
    #[schema(example = "monthly")]
    run_type: String,
    label: Option<String>,
    reported: TotalsData,
    employees: Vec<RunEmployeeBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CorrectRunBody {
    base_number: i32,
    #[schema(example = "Faltou a gratificação")]
    reason: String,
    reported: TotalsData,
    employees: Vec<RunEmployeeBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReverseRunBody {
    base_number: i32,
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WarningData {
    #[schema(example = "totals_differ")]
    code: String,
    #[schema(required = true)]
    field: Option<String>,
    #[schema(required = true)]
    derived: Option<i64>,
    #[schema(required = true)]
    reported: Option<i64>,
    #[schema(required = true)]
    employee_id: Option<Uuid>,
    #[schema(required = true)]
    rubric_id: Option<Uuid>,
    #[schema(required = true)]
    count: Option<usize>,
}

impl From<&RunWarning> for WarningData {
    fn from(warning: &RunWarning) -> Self {
        match warning {
            RunWarning::TotalsDiffer {
                field,
                derived,
                reported,
            } => Self {
                code: "totals_differ".to_string(),
                field: Some(field.as_str().to_string()),
                derived: Some(*derived),
                reported: Some(*reported),
                employee_id: None,
                rubric_id: None,
                count: None,
            },
            RunWarning::RepeatedRubric {
                employee_id,
                rubric_id,
                count,
            } => Self {
                code: "rubric_repeated".to_string(),
                field: None,
                derived: None,
                reported: None,
                employee_id: Some(*employee_id),
                rubric_id: Some(*rubric_id),
                count: Some(*count),
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RubricLineData {
    rubric_id: Uuid,
    nature: String,
    #[schema(required = true)]
    reference: Option<i64>,
    amount: i64,
    position: i16,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunEmployeeData {
    id: Uuid,
    employee_id: Uuid,
    partner_id: Uuid,
    #[schema(required = true)]
    employee_name: Option<String>,
    employee_purged: bool,
    #[schema(required = true)]
    job_title: Option<String>,
    base_salary: i64,
    monthly_hours: i32,
    inss_base: i64,
    fgts_base: i64,
    fgts_amount: i64,
    irrf_base: i64,
    totals: TotalsData,
    lines: Vec<RubricLineData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunData {
    id: Uuid,
    competence: NaiveDate,
    run_type: String,
    #[schema(required = true)]
    label: Option<String>,
    number: i32,
    current_number: i32,
    kind: String,
    void: bool,
    source: String,
    #[schema(required = true)]
    import_id: Option<Uuid>,
    #[schema(required = true)]
    reason: Option<String>,
    totals: TotalsData,
    #[schema(required = true)]
    reported: Option<TotalsData>,
    #[schema(example = "matches")]
    totals_status: String,
    warnings: Vec<WarningData>,
    employees: Vec<RunEmployeeData>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

impl RunData {
    pub fn new(detail: &RunDetail, names: &EmployeeNames) -> Self {
        let version = &detail.version;
        let reported = version.reported();
        Self {
            id: detail.run.id(),
            competence: detail.run.competence().first_day(),
            run_type: detail.run.run_type().as_str().to_string(),
            label: detail.run.label().map(str::to_string),
            number: version.number(),
            current_number: detail.current_number,
            kind: version.kind().as_str().to_string(),
            void: version.is_void(),
            source: version.source().as_str().to_string(),
            import_id: version.import_id(),
            reason: version.reason().map(str::to_string),
            totals: detail.totals.into(),
            reported: reported.map(TotalsData::from),
            totals_status: totals_status(reported, detail.totals),
            warnings: detail.warnings.iter().map(WarningData::from).collect(),
            employees: version
                .employees()
                .iter()
                .map(|employee| RunEmployeeData {
                    id: employee.id(),
                    employee_id: employee.employee_id(),
                    partner_id: employee.partner_id(),
                    employee_name: names.name(employee.partner_id()),
                    employee_purged: names.purged(employee.partner_id()),
                    job_title: (!names.purged(employee.partner_id()))
                        .then(|| employee.job_title().to_string()),
                    base_salary: employee.base_salary(),
                    monthly_hours: employee.monthly_hours(),
                    inss_base: employee.bases().inss_base,
                    fgts_base: employee.bases().fgts_base,
                    fgts_amount: employee.bases().fgts_amount,
                    irrf_base: employee.bases().irrf_base,
                    totals: employee.totals().into(),
                    lines: employee
                        .lines()
                        .iter()
                        .map(|line| RubricLineData {
                            rubric_id: line.rubric_id(),
                            nature: line.nature().as_str().to_string(),
                            reference: line.reference(),
                            amount: line.amount(),
                            position: line.position(),
                        })
                        .collect(),
                })
                .collect(),
            created_by: version.created_by(),
            created_at: version.created_at(),
        }
    }
}

fn totals_status(reported: Option<Totals>, derived: Totals) -> String {
    match reported {
        None => "void",
        Some(reported) if reported == derived => "matches",
        Some(_) => "differs",
    }
    .to_string()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunBody {
    data: RunData,
}

pub(crate) async fn names_of(
    usecases: &UseCases,
    actor: &Actor,
    detail: &RunDetail,
) -> Result<EmployeeNames, UseCaseError> {
    usecases
        .employee_names
        .handle(
            actor,
            detail
                .version
                .employees()
                .iter()
                .map(|employee| employee.partner_id()),
        )
        .await
}

pub(crate) async fn run_body(
    usecases: &UseCases,
    actor: &Actor,
    detail: &RunDetail,
) -> Result<Json<RunBody>, UseCaseError> {
    let names = names_of(usecases, actor, detail).await?;
    Ok(Json(RunBody {
        data: RunData::new(detail, &names),
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VersionSummaryData {
    number: i32,
    void: bool,
    #[schema(example = "manual")]
    source: String,
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true)]
    reported: Option<TotalsData>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunDocumentData {
    document_id: Uuid,
    media_type: String,
    size_bytes: i64,
    #[schema(required = true)]
    document_date: Option<NaiveDate>,
    retain_until: NaiveDate,
    purged: bool,
    attached_by: Uuid,
    attached_at: DateTime<Utc>,
}

impl RunDocumentData {
    pub fn new(link: &RunDocument, document: &Document) -> Self {
        Self {
            document_id: document.id(),
            media_type: document.media_type().to_string(),
            size_bytes: document.size_bytes(),
            document_date: document.document_date(),
            retain_until: document.retain_until(),
            purged: document.purged_at().is_some(),
            attached_by: link.attached_by(),
            attached_at: link.attached_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunDetailBody {
    data: RunData,
    versions: Vec<VersionSummaryData>,
    documents: Vec<RunDocumentData>,
}

fn versions_of(response: &GetRunResponse) -> Vec<VersionSummaryData> {
    response
        .versions
        .iter()
        .map(|version| VersionSummaryData {
            number: version.number,
            void: version.void,
            source: version.source.clone(),
            reason: version.reason.clone(),
            reported: version.reported.map(TotalsData::from),
            created_by: version.created_by,
            created_at: version.created_at,
        })
        .collect()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunSummaryData {
    id: Uuid,
    competence: NaiveDate,
    run_type: String,
    #[schema(required = true)]
    label: Option<String>,
    current_number: i32,
    void: bool,
    employees: i64,
    totals: TotalsData,
    #[schema(required = true)]
    reported: Option<TotalsData>,
    totals_status: String,
    created_at: DateTime<Utc>,
}

impl RunSummaryData {
    fn new(summary: &RunSummary) -> Self {
        Self {
            id: summary.run.id(),
            competence: summary.run.competence().first_day(),
            run_type: summary.run.run_type().as_str().to_string(),
            label: summary.run.label().map(str::to_string),
            current_number: summary.current_number,
            void: summary.void,
            employees: summary.employees,
            totals: summary.totals.into(),
            reported: summary.reported.map(TotalsData::from),
            totals_status: if summary.void {
                "void".to_string()
            } else {
                totals_status(summary.reported, summary.totals)
            },
            created_at: summary.run.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunCountsData {
    total: i64,
    void: i64,
    differs: i64,
}

impl From<RunCounts> for RunCountsData {
    fn from(counts: RunCounts) -> Self {
        Self {
            total: counts.total,
            void: counts.void,
            differs: counts.differs,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunListMeta {
    page: u32,
    per_page: u32,
    total: i64,
    missing_competences: Vec<NaiveDate>,
    counts: RunCountsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunListBody {
    data: Vec<RunSummaryData>,
    meta: RunListMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VersionListBody {
    data: Vec<VersionSummaryData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftEmployeeData {
    employee_id: Uuid,
    partner_id: Uuid,
    #[schema(required = true)]
    employee_name: Option<String>,
    employee_purged: bool,
    job_title: String,
    #[schema(required = true)]
    base_salary: Option<i64>,
    #[schema(required = true)]
    monthly_hours: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftDefaultsBody {
    data: Vec<DraftEmployeeData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeeDiffData {
    employee_id: Uuid,
    partner_id: Uuid,
    #[schema(required = true)]
    employee_name: Option<String>,
    employee_purged: bool,
    #[schema(example = "changed")]
    change: String,
    fields: Vec<String>,
    #[schema(required = true)]
    before: Option<TotalsData>,
    #[schema(required = true)]
    after: Option<TotalsData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiffBody {
    number: i32,
    against: i32,
    data: Vec<EmployeeDiffData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunExistsDetail {
    #[schema(example = "run_exists")]
    code: String,
    message: String,
    run_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RunExistsBody {
    error: RunExistsDetail,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RunListQuery {
    #[param(example = "2026-01-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-12-01")]
    to: Option<NaiveDate>,
    #[param(example = "monthly")]
    run_type: Option<String>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DraftDefaultsQuery {
    #[param(example = "2026-11-01")]
    competence: NaiveDate,
    #[param(example = "monthly")]
    run_type: String,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VersionQuery {
    version: Option<i32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct DiffPath {
    id: Uuid,
    number: i32,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DiffQuery {
    against: Option<i32>,
}

#[utoipa::path(
    get,
    path = "/payroll/runs",
    operation_id = "payroll_run_list",
    tag = "payroll",
    security(("session" = [])),
    params(RunListQuery),
    responses(
        (status = 200, description = "Runs by competência (newest first) with their current version's derived totals; `meta.missing_competences` lists the months with active registered employees and no monthly run from day 10 of the next month on", body = RunListBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid filter or page (`invalid`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<RunListQuery>,
) -> Result<Json<RunListBody>, UseCaseError> {
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = usecases
        .list_runs
        .handle(
            &actor,
            ListRunsRequest {
                from: query.from,
                to: query.to,
                run_type: query.run_type,
                page,
            },
        )
        .await?;
    Ok(Json(RunListBody {
        data: response.data.iter().map(RunSummaryData::new).collect(),
        meta: RunListMeta {
            page: page.page(),
            per_page: page.per_page(),
            total: response.meta.total,
            missing_competences: response
                .missing_competences
                .iter()
                .map(|competence| competence.first_day())
                .collect(),
            counts: response.counts.into(),
        },
    }))
}

#[utoipa::path(
    get,
    path = "/payroll/runs/draft-defaults",
    operation_id = "payroll_run_draft_defaults",
    tag = "payroll",
    security(("session" = [])),
    params(DraftDefaultsQuery),
    responses(
        (status = 200, description = "Active registered employees of the competência with the last monthly line's job title, base salary and hours", body = DraftDefaultsBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid competência or run type (`invalid`)", body = ErrorBody),
    )
)]
pub async fn draft_defaults(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<DraftDefaultsQuery>,
) -> Result<Json<DraftDefaultsBody>, UseCaseError> {
    let response = usecases
        .draft_defaults
        .handle(
            &actor,
            GetDraftDefaultsRequest {
                competence: query.competence,
                run_type: query.run_type,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(
            &actor,
            response.data.iter().map(|employee| employee.partner_id),
        )
        .await?;
    Ok(Json(DraftDefaultsBody {
        data: response
            .data
            .into_iter()
            .map(|employee| DraftEmployeeData {
                employee_id: employee.employee_id,
                partner_id: employee.partner_id,
                employee_name: names.name(employee.partner_id),
                employee_purged: names.purged(employee.partner_id),
                job_title: employee.job_title,
                base_salary: employee.base_salary,
                monthly_hours: employee.monthly_hours,
            })
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/runs",
    operation_id = "payroll_run_record",
    tag = "payroll",
    security(("session" = [])),
    request_body = RecordRunBody,
    responses(
        (status = 201, description = "Version 1 of the run, with derived totals and warnings (a mismatch with the reported totals warns, never blocks)", body = RunBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "A run of this type and competência exists (`run_exists`, with its `run_id`)", body = RunExistsBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), over the money cap (`payroll_overflow`), or its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn record(
    State(usecases): PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<RecordRunBody>,
) -> Result<Response, UseCaseError> {
    let request = RecordRunRequest {
        competence: body.competence,
        run_type: body.run_type,
        label: body.label,
        reported: body.reported.input(),
        employees: body
            .employees
            .into_iter()
            .map(RunEmployeeBody::input)
            .collect(),
    };
    let existing = usecases.record_run.existing_run(&actor, &request).await;
    match usecases.record_run.handle(&actor, request).await {
        Ok(response) => Ok((
            StatusCode::CREATED,
            run_body(&usecases, &actor, &response.data).await?,
        )
            .into_response()),
        Err(UseCaseError::Conflict {
            code: "run_exists",
            message,
        }) => match existing {
            Ok(Some(run_id)) => Ok((
                StatusCode::CONFLICT,
                Json(RunExistsBody {
                    error: RunExistsDetail {
                        code: "run_exists".to_string(),
                        message,
                        run_id,
                    },
                }),
            )
                .into_response()),
            _ => Err(UseCaseError::Conflict {
                code: "run_exists",
                message,
            }),
        },
        Err(other) => Err(other),
    }
}

#[utoipa::path(
    get,
    path = "/payroll/runs/{id}",
    operation_id = "payroll_run_get",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath, VersionQuery),
    responses(
        (status = 200, description = "The current version (or `version`), its derived totals and warnings, the version list and the attached documents", body = RunDetailBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such run or version in the company (`not_found`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiQuery(query): ApiQuery<VersionQuery>,
) -> Result<Json<RunDetailBody>, UseCaseError> {
    let response = usecases
        .get_run
        .handle(
            &actor,
            GetRunRequest {
                id: path.id,
                version: query.version,
            },
        )
        .await?;
    let names = names_of(&usecases, &actor, &response.data).await?;
    Ok(Json(RunDetailBody {
        data: RunData::new(&response.data, &names),
        versions: versions_of(&response),
        documents: response
            .documents
            .iter()
            .map(|(link, document)| RunDocumentData::new(link, document))
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/payroll/runs/{id}/versions",
    operation_id = "payroll_run_versions",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    responses(
        (status = 200, description = "Every version of the run, oldest first", body = VersionListBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such run in the company (`not_found`)", body = ErrorBody),
    )
)]
pub async fn versions(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
) -> Result<Json<VersionListBody>, UseCaseError> {
    let response = usecases
        .get_run
        .handle(
            &actor,
            GetRunRequest {
                id: path.id,
                version: None,
            },
        )
        .await?;
    Ok(Json(VersionListBody {
        data: versions_of(&response),
    }))
}

#[utoipa::path(
    get,
    path = "/payroll/runs/{id}/versions/{number}/diff",
    operation_id = "payroll_run_diff",
    tag = "payroll",
    security(("session" = [])),
    params(DiffPath, DiffQuery),
    responses(
        (status = 200, description = "Per employee: added, removed, changed (with the changed fields) or same, against `against` (default the previous version)", body = DiffBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such run or version (`not_found`)", body = ErrorBody),
    )
)]
pub async fn diff(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<DiffPath>,
    ApiQuery(query): ApiQuery<DiffQuery>,
) -> Result<Json<DiffBody>, UseCaseError> {
    let response = usecases
        .diff_run
        .handle(
            &actor,
            DiffRunVersionsRequest {
                run_id: path.id,
                number: path.number,
                against: query.against,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(&actor, response.data.iter().map(|change| change.partner_id))
        .await?;
    Ok(Json(DiffBody {
        number: response.number,
        against: response.against,
        data: response
            .data
            .into_iter()
            .map(|change| EmployeeDiffData {
                employee_id: change.employee_id,
                partner_id: change.partner_id,
                employee_name: names.name(change.partner_id),
                employee_purged: names.purged(change.partner_id),
                change: change.change.as_str().to_string(),
                fields: change
                    .fields
                    .iter()
                    .map(|field| field.to_string())
                    .collect(),
                before: change.before.map(TotalsData::from),
                after: change.after.map(TotalsData::from),
            })
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/runs/{id}/versions",
    operation_id = "payroll_run_correct",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = CorrectRunBody,
    responses(
        (status = 201, description = "Version n+1, a full snapshot", body = RunBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such run in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "`base_number` is no longer the current version (`run_changed`)", body = ErrorBody),
        (status = 422, description = "Invalid data or no reason (`invalid`), or its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn correct(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<CorrectRunBody>,
) -> Result<(StatusCode, Json<RunBody>), UseCaseError> {
    let response = usecases
        .correct_run
        .handle(
            &actor,
            CorrectRunRequest {
                run_id: path.id,
                base_number: body.base_number,
                reason: body.reason,
                reported: body.reported.input(),
                employees: body
                    .employees
                    .into_iter()
                    .map(RunEmployeeBody::input)
                    .collect(),
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        run_body(&usecases, &actor, &response.data).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/payroll/runs/{id}/reverse",
    operation_id = "payroll_run_reverse",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = ReverseRunBody,
    responses(
        (status = 201, description = "A reversal version: the run counts for nothing until a new version is recorded", body = RunBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such run in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Stale `base_number` (`run_changed`) or already void (`run_void`)", body = ErrorBody),
        (status = 422, description = "No reason (`invalid`), or its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn reverse(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<ReverseRunBody>,
) -> Result<(StatusCode, Json<RunBody>), UseCaseError> {
    let response = usecases
        .reverse_run
        .handle(
            &actor,
            ReverseRunRequest {
                run_id: path.id,
                base_number: body.base_number,
                reason: body.reason,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        run_body(&usecases, &actor, &response.data).await?,
    ))
}
