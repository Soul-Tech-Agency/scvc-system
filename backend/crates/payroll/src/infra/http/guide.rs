use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::usecases::guide::payables::{GuidePayable, ListGuidePayablesRequest};
use crate::application::usecases::guide::record::RecordGuideRequest;
use crate::application::usecases::guide::remove::RemoveGuideRequest;
use crate::application::usecases::guide::update::UpdateGuideRequest;
use crate::application::usecases::guide::{LineRequest, TitleRequest};
use crate::enterprise::entities::guide::Guide;

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct GuideTitleBody {
    title_id: Uuid,
    #[schema(example = "personnel")]
    role: String,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct GuideLineBody {
    revenue_code_id: Uuid,
    #[schema(example = 40_903)]
    amount: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordGuideBody {
    #[schema(example = "2026-10-01")]
    competence: NaiveDate,
    #[schema(example = "dctfweb_darf")]
    guide_kind: String,
    #[schema(example = "monthly")]
    period: Option<String>,
    titles: Vec<GuideTitleBody>,
    #[serde(default)]
    lines: Vec<GuideLineBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateGuideBody {
    version: i64,
    titles: Option<Vec<GuideTitleBody>>,
    lines: Option<Vec<GuideLineBody>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuideData {
    id: Uuid,
    competence: NaiveDate,
    guide_kind: String,
    period: String,
    version: i64,
    titles: Vec<GuideTitleBody>,
    lines: Vec<GuideLineBody>,
    created_at: DateTime<Utc>,
}

impl GuideData {
    pub fn new(guide: &Guide) -> Self {
        Self {
            id: guide.id(),
            competence: guide.competence().first_day(),
            guide_kind: guide.kind().as_str().to_string(),
            period: guide.period().as_str().to_string(),
            version: guide.version(),
            titles: guide
                .titles()
                .iter()
                .map(|title| GuideTitleBody {
                    title_id: title.title_id,
                    role: title.role.as_str().to_string(),
                })
                .collect(),
            lines: guide
                .lines()
                .iter()
                .map(|line| GuideLineBody {
                    revenue_code_id: line.revenue_code_id,
                    amount: line.amount,
                })
                .collect(),
            created_at: guide.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuideBody {
    data: GuideData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuidePayableData {
    id: Uuid,
    /// Null for a bill with no payee.
    #[schema(required = true)]
    payee_name: Option<String>,
    due_on: NaiveDate,
    #[schema(example = 40_903)]
    total: i64,
}

impl From<GuidePayable> for GuidePayableData {
    fn from(payable: GuidePayable) -> Self {
        Self {
            id: payable.id,
            payee_name: payable.payee_name,
            due_on: payable.due_on,
            total: payable.total,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuidePayableListBody {
    data: Vec<GuidePayableData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GuidePayablesQuery {
    #[param(example = "2026-10-01")]
    competence: NaiveDate,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VersionQuery {
    version: i64,
}

fn titles(body: Vec<GuideTitleBody>) -> Vec<TitleRequest> {
    body.into_iter()
        .map(|title| TitleRequest {
            title_id: title.title_id,
            role: title.role,
        })
        .collect()
}

fn lines(body: Vec<GuideLineBody>) -> Vec<LineRequest> {
    body.into_iter()
        .map(|line| LineRequest {
            revenue_code_id: line.revenue_code_id,
            amount: line.amount,
        })
        .collect()
}

#[utoipa::path(
    get,
    path = "/payroll/guides/payables",
    operation_id = "payroll_guide_payables",
    tag = "payroll",
    security(("session" = [])),
    params(GuidePayablesQuery),
    responses(
        (status = 200, description = "The bills a guide of the competência can be linked to, by due date: of a payroll category, due up to 4 months after its first day, not linked to another guide, never an employee's pay. Without both `title:read` and `payroll:read`, only the ones of a payee with a CNPJ", body = GuidePayableListBody),
        (status = 403, description = "Missing `payroll_guide:manage`, or `payroll:read` and `title:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid competência (`invalid`)", body = ErrorBody),
    )
)]
pub async fn payables(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<GuidePayablesQuery>,
) -> Result<Json<GuidePayableListBody>, UseCaseError> {
    let response = usecases
        .list_guide_payables
        .handle(
            &actor,
            ListGuidePayablesRequest {
                competence: query.competence,
            },
        )
        .await?;
    Ok(Json(GuidePayableListBody {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/guides",
    operation_id = "payroll_guide_link",
    tag = "payroll",
    security(("session" = [])),
    request_body = RecordGuideBody,
    responses(
        (status = 201, description = "The guide linked to its finance payables, with its breakdown by revenue code", body = GuideBody),
        (status = 403, description = "Missing `payroll_guide:manage`, or `payroll:create` and `payroll:read`, with `title:read` when it links titles (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A title or revenue code of another company or missing, or a title the member's list doesn't offer (`not_found`)", body = ErrorBody),
        (status = 409, description = "A title already linked to another guide (`title_linked`)", body = ErrorBody),
        (status = 422, description = "A personnel title outside a payroll category (`guide_category_not_payroll`), a Funrural/other title in one (`guide_category_payroll`), invalid data (`invalid`), or its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn record(
    State(usecases): PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<RecordGuideBody>,
) -> Result<(StatusCode, Json<GuideBody>), UseCaseError> {
    let response = usecases
        .record_guide
        .handle(
            &actor,
            RecordGuideRequest {
                competence: body.competence,
                guide_kind: body.guide_kind,
                period: body.period,
                titles: titles(body.titles),
                lines: lines(body.lines),
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(GuideBody {
            data: GuideData::new(&response.data),
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/payroll/guides/{id}",
    operation_id = "payroll_guide_update",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = UpdateGuideBody,
    responses(
        (status = 200, description = "The guide with its new titles and/or breakdown (the old ones stay as history)", body = GuideBody),
        (status = 403, description = "Missing `payroll_guide:manage`, or `payroll:update` and `payroll:read`, with `title:read` when it links titles (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such guide or code, or a title that is missing or that the member's list doesn't offer (`not_found`)", body = ErrorBody),
        (status = 409, description = "Stale `version` (`conflict`) or a title linked elsewhere (`title_linked`)", body = ErrorBody),
        (status = 422, description = "Category rules or invalid data, the guide was removed (`guide_removed`), or its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<UpdateGuideBody>,
) -> Result<Json<GuideBody>, UseCaseError> {
    let response = usecases
        .update_guide
        .handle(
            &actor,
            UpdateGuideRequest {
                id: path.id,
                version: body.version,
                titles: body.titles.map(titles),
                lines: body.lines.map(lines),
            },
        )
        .await?;
    Ok(Json(GuideBody {
        data: GuideData::new(&response.data),
    }))
}

#[utoipa::path(
    delete,
    path = "/payroll/guides/{id}",
    operation_id = "payroll_guide_unlink",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath, VersionQuery),
    responses(
        (status = 204, description = "Removed; its titles are released and can be linked again"),
        (status = 403, description = "Missing `payroll_guide:manage`, or `payroll:update` and `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such guide (`not_found`)", body = ErrorBody),
        (status = 409, description = "Stale `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiQuery(query): ApiQuery<VersionQuery>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .remove_guide
        .handle(
            &actor,
            RemoveGuideRequest {
                id: path.id,
                version: query.version,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
