#![allow(clippy::result_large_err)]

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::extract::multipart::Multipart;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, ErrorDetail};
use shared_kernel::{Actor, DomainError, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use super::common::read_form;
use super::run::{RunBody, TotalsData, run_body};
use crate::application::usecases::import::commit::{CommitImportRequest, CommitOutcome};
use crate::application::usecases::import::problems::GetImportProblemsRequest;
use crate::application::usecases::import::template::{
    GetImportTemplateRequest, GetImportTemplateUseCase,
};
use crate::application::usecases::import::validate::ValidateImportRequest;
use crate::application::usecases::{PAYROLL_CREATE, require_write};
use crate::enterprise::entities::import::{Import, Problem};

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct ValidateImportForm {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
    #[schema(example = "2026-10-01")]
    competence: String,
    #[schema(example = "monthly")]
    run_type: String,
    mapping_id: Option<String>,
    #[schema(example = "{\"cpf\": \"CPF\"}")]
    columns: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProblemData {
    #[schema(required = true)]
    row: Option<u32>,
    #[schema(required = true)]
    column: Option<String>,
    #[schema(example = "rubric_not_found")]
    code: String,
    #[schema(example = "error")]
    severity: String,
    message: String,
}

impl From<&Problem> for ProblemData {
    fn from(problem: &Problem) -> Self {
        Self {
            row: problem.row,
            column: problem.column.clone(),
            code: problem.code.clone(),
            severity: problem.severity.as_str().to_string(),
            message: problem.message.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DetectedData {
    #[schema(required = true, example = "utf-8")]
    encoding: Option<String>,
    #[schema(required = true, example = ";")]
    separator: Option<String>,
    header: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportData {
    id: Uuid,
    format: String,
    competence: NaiveDate,
    run_type: String,
    #[schema(example = "validated")]
    status: String,
    mapping: BTreeMap<String, String>,
    problems: Vec<ProblemData>,
    validated_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

impl ImportData {
    fn new(import: &Import) -> Self {
        Self {
            id: import.id(),
            format: import.format().as_str().to_string(),
            competence: import.competence().first_day(),
            run_type: import.run_type().as_str().to_string(),
            status: import.status().as_str().to_string(),
            mapping: import.mapping().to_columns(),
            problems: import.problems().iter().map(ProblemData::from).collect(),
            validated_at: import.validated_at(),
            expires_at: import.expires_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PayrollImportBody {
    data: ImportData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ValidatedImportBody {
    data: ImportData,
    detected: DetectedData,
    employees: usize,
    totals: TotalsData,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CommitImportBody {
    reported: TotalsData,
    label: Option<String>,
    reason: Option<String>,
    base_number: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportProblemsBody {
    error: ErrorDetail,
    problems: Vec<ProblemData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TemplateQuery {
    #[param(example = "csv")]
    format: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

#[utoipa::path(
    get,
    path = "/payroll/import-template",
    operation_id = "payroll_import_template",
    tag = "payroll",
    security(("session" = [])),
    params(TemplateQuery),
    responses(
        (status = 200, description = "The `modelo-folha.csv` template", content_type = "text/csv"),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "`xlsx` not yet available (`xlsx_unavailable`) or an unknown format (`invalid`)", body = ErrorBody),
    )
)]
pub async fn template(
    actor: Actor,
    ApiQuery(query): ApiQuery<TemplateQuery>,
) -> Result<Response, UseCaseError> {
    let response = GetImportTemplateUseCase.handle(
        &actor,
        GetImportTemplateRequest {
            format: query.format,
        },
    )?;
    let mut reply = response.data.into_response();
    let headers = reply.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"modelo-folha.csv\""),
    );
    Ok(reply)
}

fn invalid(field: &'static str, message: &str) -> Response {
    UseCaseError::from(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
    .into_response()
}

#[utoipa::path(
    post,
    path = "/payroll/imports",
    operation_id = "payroll_import_validate",
    tag = "payroll",
    security(("session" = [])),
    request_body(content = ValidateImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "The dry run: the file is stored and the import is `validated` or `failed` with its problems by row (errors and warnings; CPFs masked, no names); nothing is recorded", body = ValidatedImportBody),
        (status = 400, description = "Malformed form (`bad_request`)", body = ErrorBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such saved mapping (`not_found`)", body = ErrorBody),
        (status = 413, description = "Over the upload limit (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "Empty, over 5 MB or `.xls` (`invalid`, field `file`), or invalid `competence`, `run_type` or `columns` (`invalid`)", body = ErrorBody),
    )
)]
pub async fn validate(
    State(usecases): PayrollState,
    actor: Actor,
    multipart: Multipart,
) -> Result<Response, Response> {
    // Checked before the body is read, so no file is buffered for a caller who gets 403
    // (QA Security PA-1, L-2); the use case checks again.
    require_write(&actor, PAYROLL_CREATE).map_err(IntoResponse::into_response)?;
    let form = read_form(
        multipart,
        &["competence", "run_type", "mapping_id", "columns"],
    )
    .await?;
    let competence = form
        .fields
        .get("competence")
        .and_then(|value| value.trim().parse::<NaiveDate>().ok())
        .ok_or_else(|| invalid("competence", "Informe a competência (aaaa-mm-01)."))?;
    let run_type = form
        .fields
        .get("run_type")
        .cloned()
        .ok_or_else(|| invalid("run_type", "Informe o tipo de folha."))?;
    let mapping_id = form
        .fields
        .get("mapping_id")
        .map(|value| {
            value
                .trim()
                .parse::<Uuid>()
                .map_err(|_| invalid("mapping_id", "Mapeamento inválido."))
        })
        .transpose()?;
    let columns = form
        .fields
        .get("columns")
        .map(|value| {
            serde_json::from_str::<BTreeMap<String, String>>(value)
                .map_err(|_| invalid("columns", "Mapeamento de colunas inválido."))
        })
        .transpose()?;
    let response = usecases
        .validate_import
        .handle(
            &actor,
            ValidateImportRequest {
                competence,
                run_type,
                mapping_id,
                columns,
                file_name: form.file_name,
                bytes: form.file,
            },
        )
        .await
        .map_err(IntoResponse::into_response)?;
    Ok((
        StatusCode::CREATED,
        Json(ValidatedImportBody {
            data: ImportData::new(&response.data),
            detected: DetectedData {
                encoding: response
                    .detected
                    .encoding
                    .map(|encoding| encoding.as_str().to_string()),
                separator: response
                    .detected
                    .separator
                    .map(|separator| separator.to_string()),
                header: response.detected.header,
            },
            employees: response.employees,
            totals: response.totals.into(),
        }),
    )
        .into_response())
}

#[utoipa::path(
    post,
    path = "/payroll/imports/{id}/commit",
    operation_id = "payroll_import_commit",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = CommitImportBody,
    responses(
        (status = 200, description = "The recorded run version (version 1, or n+1 of an existing run); a second commit returns the same version", body = RunBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such import (`not_found`)", body = ErrorBody),
        (status = 409, description = "The run changed (`run_changed`)", body = ErrorBody),
        (status = 410, description = "More than 24 h after validation (`import_expired`)", body = ErrorBody),
        (status = 422, description = "A failed import (`import_failed`), the re-parse found errors (`import_problems`, with `problems`), or invalid totals (`invalid`)", body = ImportProblemsBody),
    )
)]
pub async fn commit(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<CommitImportBody>,
) -> Result<Response, UseCaseError> {
    let result = usecases
        .commit_import
        .handle(
            &actor,
            CommitImportRequest {
                import_id: path.id,
                reported: body.reported.input(),
                label: body.label,
                reason: body.reason,
                base_number: body.base_number,
            },
        )
        .await;
    match result {
        Ok(response) => match response.data {
            CommitOutcome::Recorded(detail) => {
                Ok(run_body(&usecases, &actor, &detail).await?.into_response())
            }
            CommitOutcome::Problems(problems) => Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(ImportProblemsBody {
                    error: ErrorDetail {
                        code: "import_problems".to_string(),
                        message: "O arquivo tem erros agora (o cadastro mudou desde a validação)."
                            .to_string(),
                        field: None,
                        reason: None,
                        index: None,
                        balance: None,
                        harvest_id: None,
                        title_id: None,
                        contract_id: None,
                        over_contract: None,
                    },
                    problems: problems.iter().map(ProblemData::from).collect(),
                }),
            )
                .into_response()),
        },
        Err(UseCaseError::Conflict {
            code: "import_expired",
            message,
        }) => Ok(shared_kernel::http::error_response(
            StatusCode::GONE,
            "import_expired",
            &message,
        )),
        Err(other) => Err(other),
    }
}

#[utoipa::path(
    get,
    path = "/payroll/imports/{id}/problems",
    operation_id = "payroll_import_problems",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    responses(
        (status = 200, description = "The import with its stored problems", body = PayrollImportBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such import (`not_found`)", body = ErrorBody),
    )
)]
pub async fn problems(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
) -> Result<Json<PayrollImportBody>, UseCaseError> {
    let response = usecases
        .import_problems
        .handle(&actor, GetImportProblemsRequest { id: path.id })
        .await?;
    Ok(Json(PayrollImportBody {
        data: ImportData::new(&response.data),
    }))
}
