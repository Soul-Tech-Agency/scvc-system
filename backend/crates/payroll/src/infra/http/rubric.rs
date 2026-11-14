use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::repositories::traits::rubric_repository::RubricUsage;
use crate::application::usecases::rubric::RubricTermsInput;
use crate::application::usecases::rubric::list::ListRubricsRequest;
use crate::application::usecases::rubric::register::RegisterRubricRequest;
use crate::application::usecases::rubric::set_active::SetRubricActiveRequest;
use crate::application::usecases::rubric::update::UpdateRubricRequest;
use crate::enterprise::entities::rubric::Rubric;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RubricTermsBody {
    #[schema(example = "Horas extras 50%")]
    description: String,
    #[schema(example = "earning")]
    nature: String,
    in_inss_base: bool,
    in_fgts_base: bool,
    in_irrf_base: bool,
    #[schema(example = "overtime")]
    management_category: String,
    in_provision_average: Option<bool>,
}

impl RubricTermsBody {
    fn input(self) -> RubricTermsInput {
        RubricTermsInput {
            description: self.description,
            nature: self.nature,
            in_inss_base: self.in_inss_base,
            in_fgts_base: self.in_fgts_base,
            in_irrf_base: self.in_irrf_base,
            management_category: self.management_category,
            in_provision_average: self.in_provision_average,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRubricBody {
    #[schema(example = "150")]
    code: String,
    #[serde(flatten)]
    terms: RubricTermsBody,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateRubricBody {
    version: i64,
    #[serde(flatten)]
    terms: RubricTermsBody,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RubricVersionBody {
    version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RubricData {
    id: Uuid,
    code: String,
    description: String,
    nature: String,
    in_inss_base: bool,
    in_fgts_base: bool,
    in_irrf_base: bool,
    management_category: String,
    in_provision_average: bool,
    active: bool,
    usage_count: i64,
    version: i64,
    created_at: DateTime<Utc>,
}

impl RubricData {
    fn new(rubric: &Rubric, usage_count: i64) -> Self {
        Self {
            id: rubric.id(),
            code: rubric.code().to_string(),
            description: rubric.description().to_string(),
            nature: rubric.nature().as_str().to_string(),
            in_inss_base: rubric.in_inss_base(),
            in_fgts_base: rubric.in_fgts_base(),
            in_irrf_base: rubric.in_irrf_base(),
            management_category: rubric.category().as_str().to_string(),
            in_provision_average: rubric.in_provision_average(),
            active: rubric.active(),
            usage_count,
            version: rubric.version(),
            created_at: rubric.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RubricBody {
    data: RubricData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RubricListBody {
    data: Vec<RubricData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RubricQuery {
    include_inactive: Option<bool>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

fn body(rubric: &Rubric) -> Json<RubricBody> {
    Json(RubricBody {
        data: RubricData::new(rubric, 0),
    })
}

#[utoipa::path(
    get,
    path = "/payroll/rubrics",
    operation_id = "payroll_rubric_list",
    tag = "payroll",
    security(("session" = [])),
    params(RubricQuery),
    responses(
        (status = 200, description = "The company's catalog by code, with `usage_count`; inactive ones only with `include_inactive`", body = RubricListBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<RubricQuery>,
) -> Result<Json<RubricListBody>, UseCaseError> {
    let response = usecases
        .list_rubrics
        .handle(
            &actor,
            ListRubricsRequest {
                include_inactive: query.include_inactive.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(RubricListBody {
        data: response
            .data
            .iter()
            .map(|usage: &RubricUsage| RubricData::new(&usage.rubric, usage.usage_count))
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/rubrics",
    operation_id = "payroll_rubric_register",
    tag = "payroll",
    security(("session" = [])),
    request_body = RegisterRubricBody,
    responses(
        (status = 201, description = "The rubric", body = RubricBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "The code exists (`rubric_code_exists`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterRubricBody>,
) -> Result<(StatusCode, Json<RubricBody>), UseCaseError> {
    let response = usecases
        .register_rubric
        .handle(
            &actor,
            RegisterRubricRequest {
                code: body.code,
                terms: body.terms.input(),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, self::body(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/payroll/rubrics/{id}",
    operation_id = "payroll_rubric_update",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = UpdateRubricBody,
    responses(
        (status = 200, description = "The rubric; a new category or provision flag re-derives past reports", body = RubricBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rubric (`not_found`)", body = ErrorBody),
        (status = 409, description = "Stale `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<UpdateRubricBody>,
) -> Result<Json<RubricBody>, UseCaseError> {
    let response = usecases
        .update_rubric
        .handle(
            &actor,
            UpdateRubricRequest {
                id: path.id,
                version: body.version,
                terms: body.terms.input(),
            },
        )
        .await?;
    Ok(self::body(&response.data))
}

async fn set_active(
    usecases: PayrollState,
    actor: Actor,
    id: Uuid,
    version: i64,
    active: bool,
) -> Result<Json<RubricBody>, UseCaseError> {
    let State(usecases) = usecases;
    let response = usecases
        .set_rubric_active
        .handle(
            &actor,
            SetRubricActiveRequest {
                id,
                version,
                active,
            },
        )
        .await?;
    Ok(body(&response.data))
}

#[utoipa::path(
    post,
    path = "/payroll/rubrics/{id}/deactivate",
    operation_id = "payroll_rubric_deactivate",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = RubricVersionBody,
    responses(
        (status = 200, description = "The rubric, inactive: not offered and refused by the import", body = RubricBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rubric (`not_found`)", body = ErrorBody),
        (status = 409, description = "Stale `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Already inactive (`rubric_inactive`)", body = ErrorBody),
    )
)]
pub async fn deactivate(
    state: PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<RubricVersionBody>,
) -> Result<Json<RubricBody>, UseCaseError> {
    set_active(state, actor, path.id, body.version, false).await
}

#[utoipa::path(
    post,
    path = "/payroll/rubrics/{id}/reactivate",
    operation_id = "payroll_rubric_reactivate",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = RubricVersionBody,
    responses(
        (status = 200, description = "The rubric, active again", body = RubricBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rubric (`not_found`)", body = ErrorBody),
        (status = 409, description = "Stale `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Already active (`rubric_active`)", body = ErrorBody),
    )
)]
pub async fn reactivate(
    state: PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<RubricVersionBody>,
) -> Result<Json<RubricBody>, UseCaseError> {
    set_active(state, actor, path.id, body.version, true).await
}
