use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::usecases::revenue_code::list::ListRevenueCodesRequest;
use crate::application::usecases::revenue_code::register::RegisterRevenueCodeRequest;
use crate::application::usecases::revenue_code::update::UpdateRevenueCodeRequest;
use crate::enterprise::entities::revenue_code::RevenueCode;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRevenueCodeBody {
    #[schema(example = "1082")]
    code: String,
    description: String,
    #[schema(example = "third_parties")]
    component: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateRevenueCodeBody {
    version: i64,
    description: String,
    component: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevenueCodeData {
    id: Uuid,
    code: String,
    description: String,
    component: String,
    version: i64,
}

impl RevenueCodeData {
    fn new(code: &RevenueCode) -> Self {
        Self {
            id: code.id(),
            code: code.code().to_string(),
            description: code.description().to_string(),
            component: code.component().as_str().to_string(),
            version: code.version(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevenueCodeBody {
    data: RevenueCodeData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevenueCodeListBody {
    data: Vec<RevenueCodeData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

#[utoipa::path(
    get,
    path = "/payroll/revenue-codes",
    operation_id = "payroll_revenue_code_list",
    tag = "payroll",
    security(("session" = [])),
    responses(
        (status = 200, description = "The company's revenue codes (códigos de receita) by code", body = RevenueCodeListBody),
        (status = 403, description = "Missing `payroll:read` and `payroll_guide:manage` (`forbidden`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PayrollState,
    actor: Actor,
) -> Result<Json<RevenueCodeListBody>, UseCaseError> {
    let response = usecases
        .list_revenue_codes
        .handle(&actor, ListRevenueCodesRequest)
        .await?;
    Ok(Json(RevenueCodeListBody {
        data: response.data.iter().map(RevenueCodeData::new).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/revenue-codes",
    operation_id = "payroll_revenue_code_register",
    tag = "payroll",
    security(("session" = [])),
    request_body = RegisterRevenueCodeBody,
    responses(
        (status = 201, description = "The revenue code", body = RevenueCodeBody),
        (status = 403, description = "Missing `payroll_guide:manage`, or `payroll:create` and `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "The code exists (`revenue_code_exists`)", body = ErrorBody),
        (status = 422, description = "Invalid code, description or component (`invalid`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterRevenueCodeBody>,
) -> Result<(StatusCode, Json<RevenueCodeBody>), UseCaseError> {
    let response = usecases
        .register_revenue_code
        .handle(
            &actor,
            RegisterRevenueCodeRequest {
                code: body.code,
                description: body.description,
                component: body.component,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(RevenueCodeBody {
            data: RevenueCodeData::new(&response.data),
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/payroll/revenue-codes/{id}",
    operation_id = "payroll_revenue_code_update",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = UpdateRevenueCodeBody,
    responses(
        (status = 200, description = "The remapped code; reports re-derive with the new component", body = RevenueCodeBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such code (`not_found`)", body = ErrorBody),
        (status = 409, description = "Stale `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<UpdateRevenueCodeBody>,
) -> Result<Json<RevenueCodeBody>, UseCaseError> {
    let response = usecases
        .update_revenue_code
        .handle(
            &actor,
            UpdateRevenueCodeRequest {
                id: path.id,
                version: body.version,
                description: body.description,
                component: body.component,
            },
        )
        .await?;
    Ok(Json(RevenueCodeBody {
        data: RevenueCodeData::new(&response.data),
    }))
}
