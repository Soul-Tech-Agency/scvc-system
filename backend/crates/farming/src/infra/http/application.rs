use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FarmingState;
use crate::application::usecases::application::ApplicationDetails;
use crate::application::usecases::application::cancel::CancelApplicationRequest;
use crate::application::usecases::application::get::GetApplicationRequest;
use crate::application::usecases::application::list::ListApplicationsRequest;
use crate::application::usecases::application::register::RegisterApplicationRequest;
use crate::application::usecases::application::resend::ResendApplicationRequest;
use crate::enterprise::entities::application::NewItem;
use crate::enterprise::value_objects::area_unit::AreaUnit;
use crate::enterprise::value_objects::field_operation::FieldOperation;
use crate::enterprise::value_objects::stock_status::StockStatus;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AreaUnitData {
    Hectare,
    AlqueirePaulista,
    AlqueireMineiro,
}

impl From<AreaUnitData> for AreaUnit {
    fn from(unit: AreaUnitData) -> Self {
        match unit {
            AreaUnitData::Hectare => AreaUnit::Hectare,
            AreaUnitData::AlqueirePaulista => AreaUnit::AlqueirePaulista,
            AreaUnitData::AlqueireMineiro => AreaUnit::AlqueireMineiro,
        }
    }
}

impl From<AreaUnit> for AreaUnitData {
    fn from(unit: AreaUnit) -> Self {
        match unit {
            AreaUnit::Hectare => AreaUnitData::Hectare,
            AreaUnit::AlqueirePaulista => AreaUnitData::AlqueirePaulista,
            AreaUnit::AlqueireMineiro => AreaUnitData::AlqueireMineiro,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldOperationData {
    Planting,
    Fertilizing,
    Spraying,
    Fueling,
    Other,
}

impl From<FieldOperationData> for FieldOperation {
    fn from(operation: FieldOperationData) -> Self {
        match operation {
            FieldOperationData::Planting => FieldOperation::Planting,
            FieldOperationData::Fertilizing => FieldOperation::Fertilizing,
            FieldOperationData::Spraying => FieldOperation::Spraying,
            FieldOperationData::Fueling => FieldOperation::Fueling,
            FieldOperationData::Other => FieldOperation::Other,
        }
    }
}

impl From<FieldOperation> for FieldOperationData {
    fn from(operation: FieldOperation) -> Self {
        match operation {
            FieldOperation::Planting => FieldOperationData::Planting,
            FieldOperation::Fertilizing => FieldOperationData::Fertilizing,
            FieldOperation::Spraying => FieldOperationData::Spraying,
            FieldOperation::Fueling => FieldOperationData::Fueling,
            FieldOperation::Other => FieldOperationData::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationStockStatusData {
    Requested,
    Posted,
    Rejected,
    ReversalRequested,
    Canceled,
}

impl From<ApplicationStockStatusData> for StockStatus {
    fn from(status: ApplicationStockStatusData) -> Self {
        match status {
            ApplicationStockStatusData::Requested => StockStatus::Requested,
            ApplicationStockStatusData::Posted => StockStatus::Posted,
            ApplicationStockStatusData::Rejected => StockStatus::Rejected,
            ApplicationStockStatusData::ReversalRequested => StockStatus::ReversalRequested,
            ApplicationStockStatusData::Canceled => StockStatus::Canceled,
        }
    }
}

impl From<StockStatus> for ApplicationStockStatusData {
    fn from(status: StockStatus) -> Self {
        match status {
            StockStatus::Requested => ApplicationStockStatusData::Requested,
            StockStatus::Posted => ApplicationStockStatusData::Posted,
            StockStatus::Rejected => ApplicationStockStatusData::Rejected,
            StockStatus::ReversalRequested => ApplicationStockStatusData::ReversalRequested,
            StockStatus::Canceled => ApplicationStockStatusData::Canceled,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ApplicationItemBody {
    product_id: Uuid,
    #[schema(example = 100)]
    dose_per_area: i64,
    dose_area_unit: AreaUnitData,
    #[schema(example = 10_000)]
    quantity: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterApplicationBody {
    planting_id: Uuid,
    #[schema(example = "2025-11-10")]
    started_on: NaiveDate,
    #[schema(example = "2025-11-11")]
    ended_on: Option<NaiveDate>,
    #[schema(example = 2_420_000)]
    applied_area_m2: Option<i64>,
    #[schema(example = 242_000)]
    area_per_pump_m2: Option<i64>,
    operation: Option<FieldOperationData>,
    /// An active machine of the company
    machine_id: Option<Uuid>,
    #[schema(example = "Vento fraco pela manhã")]
    notes: Option<String>,
    items: Vec<ApplicationItemBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApplicationItemData {
    product_id: Uuid,
    #[schema(required = true, example = "Disperse")]
    product_name: Option<String>,
    #[schema(required = true, example = "agrochemical")]
    product_category: Option<String>,
    #[schema(required = true)]
    product_subcategory: Option<String>,
    #[schema(required = true, example = "liter")]
    product_unit: Option<String>,
    #[schema(example = 100)]
    dose_per_area: i64,
    dose_area_unit: AreaUnitData,
    #[schema(required = true, example = 1_000)]
    dose_per_pump: Option<i64>,
    #[schema(example = 10_000)]
    quantity: i64,
    #[schema(required = true)]
    movement_id: Option<Uuid>,
    #[schema(required = true, example = 50_000)]
    cost: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApplicationData {
    id: Uuid,
    planting_id: Uuid,
    #[schema(required = true)]
    field_id: Option<Uuid>,
    #[schema(required = true, example = "Talhão A")]
    field_name: Option<String>,
    #[schema(required = true, example = "Paraúna")]
    property_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(example = "2025-11-10")]
    started_on: NaiveDate,
    #[schema(required = true, example = "2025-11-11")]
    ended_on: Option<NaiveDate>,
    #[schema(example = 2_420_000)]
    applied_area_m2: i64,
    #[schema(required = true, example = 242_000)]
    area_per_pump_m2: Option<i64>,
    #[schema(required = true, example = 1_000)]
    pumps: Option<i64>,
    #[schema(required = true)]
    operation: Option<FieldOperationData>,
    #[schema(required = true)]
    machine_id: Option<Uuid>,
    #[schema(required = true, example = "Trator azul")]
    machine_name: Option<String>,
    #[schema(required = true)]
    notes: Option<String>,
    items: Vec<ApplicationItemData>,
    #[schema(example = 50_000)]
    cost: i64,
    stock_status: ApplicationStockStatusData,
    #[schema(required = true, example = "insufficient_stock")]
    stock_rejection: Option<String>,
    #[schema(required = true)]
    rejected_product_id: Option<Uuid>,
    #[schema(required = true, example = "Disperse")]
    rejected_product_name: Option<String>,
    created_at: DateTime<Utc>,
}

impl From<&ApplicationDetails> for ApplicationData {
    fn from(details: &ApplicationDetails) -> Self {
        let application = &details.application;
        let planting = details.planting.as_ref();
        Self {
            id: application.id(),
            planting_id: application.planting_id(),
            field_id: planting.map(|planting| planting.planting.field_id()),
            field_name: planting.and_then(|planting| planting.field_name.clone()),
            property_name: planting.and_then(|planting| planting.property_name.clone()),
            harvest_id: planting.map(|planting| planting.planting.harvest_id()),
            harvest_name: planting
                .and_then(|planting| planting.harvest.as_ref())
                .map(|harvest| harvest.name.clone()),
            started_on: application.started_on(),
            ended_on: application.ended_on(),
            applied_area_m2: application.applied_area_m2(),
            area_per_pump_m2: application.area_per_pump_m2(),
            pumps: application.pumps(),
            operation: application.operation().map(Into::into),
            machine_id: application.machine_id(),
            machine_name: details.machine_name.clone(),
            notes: application.notes().map(str::to_string),
            items: application
                .items()
                .iter()
                .map(|item| {
                    let product = details.product(item.product_id());
                    ApplicationItemData {
                        product_id: item.product_id(),
                        product_name: product.map(|product| product.name.clone()),
                        product_category: product.map(|product| product.category.clone()),
                        product_subcategory: product
                            .and_then(|product| product.subcategory.clone()),
                        product_unit: product.map(|product| product.unit.clone()),
                        dose_per_area: item.dose_per_area(),
                        dose_area_unit: item.dose_area_unit().into(),
                        dose_per_pump: application.dose_per_pump(item),
                        quantity: item.quantity(),
                        movement_id: item.movement_id(),
                        cost: item.cost(),
                    }
                })
                .collect(),
            cost: application.cost().unwrap_or(i64::MAX),
            stock_status: application.stock_status().into(),
            stock_rejection: application.stock_rejection().map(str::to_string),
            rejected_product_id: application.rejected_product_id(),
            rejected_product_name: application
                .rejected_product_id()
                .and_then(|id| details.product(id))
                .map(|product| product.name.clone()),
            created_at: application.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApplicationBody {
    data: ApplicationData,
}

impl ApplicationBody {
    fn new(details: &ApplicationDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApplicationListBody {
    data: Vec<ApplicationData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ApplicationListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    planting_id: Option<Uuid>,
    field_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    property_id: Option<Uuid>,
    product_id: Option<Uuid>,
    #[param(inline)]
    stock_status: Option<ApplicationStockStatusData>,
    #[param(example = "2025-11-01")]
    started_from: Option<NaiveDate>,
    #[param(example = "2025-11-30")]
    started_to: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/field-applications",
    operation_id = "farming_application_register",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per application, sent again with every retry of the same request. For 7 days, the same key and body answer the application the first request saved, and save nothing")),
    request_body = RegisterApplicationBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the application the first request saved, as it is now for a caller with `field_application:read`, and as it was created, without what the stock answered since, for any other; nothing is saved and the stock is not asked again", body = ApplicationBody),
        (status = 201, description = "The application, `Requested`: its products are asked of the farm's own stock", body = ApplicationBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_application:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such plantio (or it was removed), machine, or product in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The plantio changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The talhão was removed (`field_removed`), the farm's own stock doesn't hold an item's quantity (`insufficient_stock`), or invalid data (`invalid`, with `field`: a date in the future, an end before the start, an applied area above the planted area, a `Grain` product or a product twice on `items.<index>.product_id`, an inactive machine on `machine_id`, no items); the `Idempotency-Key` already saved an application with another body (`idempotency_key_reused`), or that application was canceled since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FarmingState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterApplicationBody>,
) -> Result<(StatusCode, Json<ApplicationBody>), UseCaseError> {
    let response = usecases
        .register_application
        .handle(
            &actor,
            RegisterApplicationRequest {
                retry,
                planting_id: body.planting_id,
                started_on: body.started_on,
                ended_on: body.ended_on,
                applied_area_m2: body.applied_area_m2,
                area_per_pump_m2: body.area_per_pump_m2,
                operation: body.operation.map(Into::into),
                machine_id: body.machine_id,
                notes: body.notes,
                items: body
                    .items
                    .into_iter()
                    .map(|item| NewItem {
                        product_id: item.product_id,
                        dose_per_area: item.dose_per_area,
                        dose_area_unit: item.dose_area_unit.into(),
                        quantity: item.quantity,
                    })
                    .collect(),
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(ApplicationBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/field-applications",
    operation_id = "farming_application_list",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(ApplicationListQuery),
    responses(
        (status = 200, description = "The company's applications, canceled ones included, by `started_on` (newest first)", body = ApplicationListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_application:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FarmingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ApplicationListQuery>,
) -> Result<Json<ApplicationListBody>, UseCaseError> {
    let response = usecases
        .list_applications
        .handle(
            &actor,
            ListApplicationsRequest {
                page: query.page,
                per_page: query.per_page,
                planting_id: query.planting_id,
                field_id: query.field_id,
                harvest_id: query.harvest_id,
                property_id: query.property_id,
                product_id: query.product_id,
                stock_status: query.stock_status.map(Into::into),
                started_from: query.started_from,
                started_to: query.started_to,
            },
        )
        .await?;
    Ok(Json(ApplicationListBody {
        data: response.data.iter().map(ApplicationData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/field-applications/{id}",
    operation_id = "farming_application_get",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The application's id")),
    responses(
        (status = 200, description = "The application; a product, safra, or talhão no longer found has its names `null`", body = ApplicationBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_application:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such application in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ApplicationBody>, UseCaseError> {
    let response = usecases
        .get_application
        .handle(&actor, GetApplicationRequest { id })
        .await?;
    Ok(Json(ApplicationBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/field-applications/{id}/resend",
    operation_id = "farming_application_resend",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The application's id")),
    responses(
        (status = 200, description = "The application, `Requested` again with the same items", body = ApplicationBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_application:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such application in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not `Rejected` (`application_not_resendable`), or the farm's own stock doesn't hold an item's quantity (`insufficient_stock`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn resend(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ApplicationBody>, UseCaseError> {
    let response = usecases
        .resend_application
        .handle(&actor, ResendApplicationRequest { id })
        .await?;
    Ok(Json(ApplicationBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/field-applications/{id}/cancel",
    operation_id = "farming_application_cancel",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The application's id")),
    responses(
        (status = 200, description = "The application: `ReversalRequested` when its products had left the stock, `Canceled` when the stock had refused it", body = ApplicationBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_application:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such application in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Still waiting for the stock (`application_awaiting_stock`), or already canceled (`application_canceled`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ApplicationBody>, UseCaseError> {
    let response = usecases
        .cancel_application
        .handle(&actor, CancelApplicationRequest { id })
        .await?;
    Ok(Json(ApplicationBody::new(&response.data)))
}
