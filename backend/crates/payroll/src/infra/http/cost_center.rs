use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::usecases::cost_center::list::ListCostCentersRequest;
use crate::application::usecases::cost_center::register::RegisterCostCenterRequest;
use crate::application::usecases::cost_center::remove::RemoveCostCenterRequest;
use crate::application::usecases::cost_center::update::UpdateCostCenterRequest;
use crate::enterprise::entities::cost_center::CostCenter;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterCostCenterBody {
    #[schema(example = "silo")]
    kind: String,
    #[schema(example = "Silo 3")]
    name: Option<String>,
    field_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCostCenterBody {
    version: i64,
    #[schema(example = "Silo pulmão")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostCenterData {
    id: Uuid,
    kind: String,
    name: String,
    #[schema(required = true)]
    field_id: Option<Uuid>,
    system: bool,
    version: i64,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl CostCenterData {
    fn new(center: &CostCenter) -> Self {
        Self {
            id: center.id(),
            kind: center.kind().as_str().to_string(),
            name: center.name().as_str().to_string(),
            field_id: center.field_id(),
            system: center.system_key().is_some(),
            version: center.version(),
            created_at: center.created_at(),
            deleted_at: center.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostCenterBody {
    data: CostCenterData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostCenterListBody {
    data: Vec<CostCenterData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

fn body(center: &CostCenter) -> Json<CostCenterBody> {
    Json(CostCenterBody {
        data: CostCenterData::new(center),
    })
}

#[utoipa::path(
    get,
    path = "/payroll/cost-centers",
    operation_id = "payroll_cost_center_list",
    tag = "payroll",
    security(("session" = [])),
    responses(
        (status = 200, description = "The company's cost centers not removed, by name", body = CostCenterListBody),
        (status = 403, description = "Missing `payroll_summary:read`, `payroll:read` and `employee:read` (`forbidden`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PayrollState,
    actor: Actor,
) -> Result<Json<CostCenterListBody>, UseCaseError> {
    let response = usecases
        .list_cost_centers
        .handle(&actor, ListCostCentersRequest)
        .await?;
    Ok(Json(CostCenterListBody {
        data: response.data.iter().map(CostCenterData::new).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/cost-centers",
    operation_id = "payroll_cost_center_register",
    tag = "payroll",
    security(("session" = [])),
    request_body = RegisterCostCenterBody,
    responses(
        (status = 201, description = "The cost center; a `field` one copies the talhão's name", body = CostCenterBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such talhão (`not_found`)", body = ErrorBody),
        (status = 409, description = "The name or the talhão exists (`cost_center_exists`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterCostCenterBody>,
) -> Result<(StatusCode, Json<CostCenterBody>), UseCaseError> {
    let response = usecases
        .register_cost_center
        .handle(
            &actor,
            RegisterCostCenterRequest {
                kind: body.kind,
                name: body.name,
                field_id: body.field_id,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, self::body(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/payroll/cost-centers/{id}",
    operation_id = "payroll_cost_center_update",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = UpdateCostCenterBody,
    responses(
        (status = 200, description = "The renamed cost center", body = CostCenterBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such cost center (`not_found`)", body = ErrorBody),
        (status = 409, description = "The name exists (`cost_center_exists`) or stale `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid name (`invalid`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<UpdateCostCenterBody>,
) -> Result<Json<CostCenterBody>, UseCaseError> {
    let response = usecases
        .update_cost_center
        .handle(
            &actor,
            UpdateCostCenterRequest {
                id: path.id,
                version: body.version,
                name: body.name,
            },
        )
        .await?;
    Ok(self::body(&response.data))
}

#[utoipa::path(
    delete,
    path = "/payroll/cost-centers/{id}",
    operation_id = "payroll_cost_center_remove",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    responses(
        (status = 200, description = "The removed cost center", body = CostCenterBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such cost center (`not_found`)", body = ErrorBody),
        (status = 422, description = "Administrativo (`cost_center_system`) or in use now or later (`cost_center_in_use`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
) -> Result<Json<CostCenterBody>, UseCaseError> {
    let response = usecases
        .remove_cost_center
        .handle(&actor, RemoveCostCenterRequest { id: path.id })
        .await?;
    Ok(body(&response.data))
}
