use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{DryingState, present};
use crate::application::usecases::reading::add::AddReadingRequest;
use crate::application::usecases::reading::remove::RemoveReadingRequest;
use crate::application::usecases::reading::update::UpdateReadingRequest;
use crate::application::usecases::shift::get::GetShiftRequest;
use crate::application::usecases::shift::list::ListShiftsRequest;
use crate::application::usecases::shift::purge::PurgeShiftRequest;
use crate::application::usecases::shift::register::{ReadingInput, RegisterShiftRequest};
use crate::application::usecases::shift::remove::RemoveShiftRequest;
use crate::application::usecases::shift::update::UpdateShiftRequest;
use crate::application::usecases::shift::{ShiftLabels, ShiftResponse};
use crate::enterprise::entities::shift::{Reading, ReadingValues, Shift};
use crate::enterprise::value_objects::shift_period::ShiftPeriod;

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShiftPeriodData {
    Day,
    Night,
}

impl From<ShiftPeriod> for ShiftPeriodData {
    fn from(period: ShiftPeriod) -> Self {
        match period {
            ShiftPeriod::Day => Self::Day,
            ShiftPeriod::Night => Self::Night,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadingBody {
    #[schema(example = "2026-03-15T07:30:00-03:00")]
    read_at: DateTime<Utc>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "18.5")]
    moisture_in: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "13.5")]
    moisture_out: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<Vec<Option<String>>>, example = json!(["85.0", "42.0", "38.0"]))]
    temperatures: Option<[Option<Decimal>; 3]>,
    #[serde(default)]
    silo_id: Option<Uuid>,
}

impl ReadingBody {
    fn values(&self) -> ReadingValues {
        ReadingValues {
            moisture_in: self.moisture_in,
            moisture_out: self.moisture_out,
            temperatures: self.temperatures.unwrap_or_default(),
            silo_id: self.silo_id,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterShiftBody {
    dryer_id: Uuid,
    #[schema(example = "2026-03-15")]
    date: NaiveDate,
    #[schema(value_type = ShiftPeriodData, example = "day")]
    period: String,
    operator_user_id: Option<Uuid>,
    #[schema(example = "João")]
    helper_name: Option<String>,
    product_id: Option<Uuid>,
    notes: Option<String>,
    #[serde(default)]
    readings: Vec<ReadingBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateShiftBody {
    operator_user_id: Option<Uuid>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    helper_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    product_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateReadingBody {
    #[schema(example = "2026-03-15T08:00:00-03:00")]
    read_at: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "18.5")]
    moisture_in: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "13.5")]
    moisture_out: Option<Option<Decimal>>,
    #[schema(value_type = Option<Vec<Option<String>>>, example = json!(["85", "42", "38"]))]
    temperatures: Option<[Option<Decimal>; 3]>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    silo_id: Option<Option<Uuid>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReadingData {
    id: Uuid,
    read_at: DateTime<Utc>,
    #[schema(value_type = Option<String>, required = true, example = "18.5")]
    moisture_in: Option<Decimal>,
    #[schema(value_type = Option<String>, required = true, example = "13.5")]
    moisture_out: Option<Decimal>,
    #[schema(value_type = Vec<Option<String>>, example = json!(["85", "42", "38"]))]
    temperatures: [Option<Decimal>; 3],
    #[schema(required = true)]
    silo_id: Option<Uuid>,
    #[schema(required = true, example = "Silo 3")]
    silo_name: Option<String>,
}

impl ReadingData {
    fn new(reading: &Reading, labels: &ShiftLabels) -> Self {
        let values = reading.values();
        Self {
            id: reading.id(),
            read_at: reading.read_at(),
            moisture_in: values.moisture_in,
            moisture_out: values.moisture_out,
            temperatures: values.temperatures,
            silo_id: values.silo_id,
            silo_name: values
                .silo_id
                .and_then(|id| labels.silo_name(id))
                .map(str::to_string),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShiftSummaryData {
    id: Uuid,
    dryer_id: Uuid,
    #[schema(required = true, example = "Secador 1")]
    dryer_name: Option<String>,
    #[schema(example = "2026-03-15")]
    date: NaiveDate,
    period: ShiftPeriodData,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    operator_user_id: Uuid,
    #[schema(required = true, example = "Carlos")]
    operator_name: Option<String>,
    #[schema(required = true, example = "João")]
    helper_name: Option<String>,
    #[schema(required = true)]
    product_id: Option<Uuid>,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    notes: Option<String>,
    #[schema(example = 12)]
    reading_count: i64,
    #[schema(value_type = Option<String>, required = true, example = "18.6")]
    avg_moisture_in: Option<Decimal>,
    #[schema(value_type = Option<String>, required = true, example = "13.4")]
    avg_moisture_out: Option<Decimal>,
    #[schema(value_type = Option<String>, required = true, example = "5.2")]
    points_removed: Option<Decimal>,
    version: i64,
    created_at: DateTime<Utc>,
}

impl ShiftSummaryData {
    fn new(shift: &Shift, labels: &ShiftLabels) -> Self {
        Self {
            id: shift.id(),
            dryer_id: shift.dryer_id(),
            dryer_name: labels
                .dryer(shift.dryer_id())
                .map(|dryer| dryer.name().to_string()),
            date: shift.date(),
            period: shift.period().into(),
            starts_at: shift.starts_at(),
            ends_at: shift.ends_at(),
            operator_user_id: shift.operator_user_id(),
            operator_name: labels
                .operator_name(shift.operator_user_id())
                .map(str::to_string),
            helper_name: shift.helper_name().map(str::to_string),
            product_id: shift.product_id(),
            product_name: shift
                .product_id()
                .and_then(|id| labels.product_name(id))
                .map(str::to_string),
            notes: shift.notes().map(str::to_string),
            reading_count: shift.readings().len() as i64,
            avg_moisture_in: shift.avg_moisture_in(),
            avg_moisture_out: shift.avg_moisture_out(),
            points_removed: shift.points_removed(),
            version: shift.version(),
            created_at: shift.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShiftData {
    #[serde(flatten)]
    summary: ShiftSummaryData,
    #[schema(required = true, example = json!(["Temperatura 1", "Temperatura 2", "Temperatura 3"]))]
    temperature_names: Option<[String; 3]>,
    readings: Vec<ReadingData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShiftBody {
    data: ShiftData,
}

impl ShiftBody {
    fn new(response: &ShiftResponse) -> Self {
        let (shift, labels) = (&response.data, &response.labels);
        Self {
            data: ShiftData {
                summary: ShiftSummaryData::new(shift, labels),
                temperature_names: labels
                    .dryer(shift.dryer_id())
                    .map(|dryer| dryer.temperature_names().clone()),
                readings: shift
                    .readings()
                    .iter()
                    .map(|reading| ReadingData::new(reading, labels))
                    .collect(),
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShiftListBody {
    data: Vec<ShiftSummaryData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ShiftListQuery {
    dryer_id: Option<Uuid>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    #[param(value_type = Option<ShiftPeriodData>)]
    period: Option<String>,
    operator_user_id: Option<Uuid>,
    product_id: Option<Uuid>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct ReadingPath {
    id: Uuid,
    reading_id: Uuid,
}

fn shift_body(response: ShiftResponse) -> Json<ShiftBody> {
    Json(ShiftBody::new(&response))
}

#[utoipa::path(
    post,
    path = "/drying-shifts",
    operation_id = "drying_shift_register",
    tag = "drying",
    security(("session" = [])),
    request_body(
        content = RegisterShiftBody,
        description = "`operator_user_id` absent is the user who opens the shift; `readings` optional, each on a slot of the shift's half-hour grid"
    ),
    responses(
        (status = 201, description = "The shift opened, with its readings in time order", body = ShiftBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:create`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such dryer, member, product, or silo in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "The shift already open (`shift_exists`), two readings on one slot (`reading_exists`), or a change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A date in the future, a removed dryer or silo, a product not grain, a reading off the grid, outside the shift, beyond the next slot, with a bad value or none (`invalid`, with `field`, `readings.<index>.<field>` for a reading)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): DryingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterShiftBody>,
) -> Result<(StatusCode, Json<ShiftBody>), UseCaseError> {
    let response = usecases
        .register_shift
        .handle(
            &actor,
            RegisterShiftRequest {
                dryer_id: body.dryer_id,
                date: body.date,
                period: body.period,
                operator_user_id: body.operator_user_id,
                helper_name: body.helper_name,
                product_id: body.product_id,
                notes: body.notes,
                readings: body
                    .readings
                    .iter()
                    .map(|reading| ReadingInput {
                        read_at: reading.read_at,
                        values: reading.values(),
                    })
                    .collect(),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, shift_body(response)))
}

#[utoipa::path(
    get,
    path = "/drying-shifts",
    operation_id = "drying_shift_list",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(ShiftListQuery),
    responses(
        (status = 200, description = "The shifts not removed, without their readings, by date descending, night before day, then the dryer's name", body = ShiftListBody),
        (status = 400, description = "A malformed filter (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "A bad page or period, or `from` after `to` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): DryingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ShiftListQuery>,
) -> Result<Json<ShiftListBody>, UseCaseError> {
    let response = usecases
        .list_shifts
        .handle(
            &actor,
            ListShiftsRequest {
                dryer_id: query.dryer_id,
                from: query.from,
                to: query.to,
                period: query.period,
                operator_user_id: query.operator_user_id,
                product_id: query.product_id,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(ShiftListBody {
        data: response
            .data
            .iter()
            .map(|shift| ShiftSummaryData::new(shift, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/drying-shifts/{id}",
    operation_id = "drying_shift_get",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The shift's id")),
    responses(
        (status = 200, description = "The shift with its readings in time order and its dryer's temperature names; the screen derives the half-hour slots from `starts_at` to `ends_at`", body = ShiftBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such shift not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ShiftBody>, UseCaseError> {
    let response = usecases
        .get_shift
        .handle(&actor, GetShiftRequest { id })
        .await?;
    Ok(shift_body(response))
}

#[utoipa::path(
    patch,
    path = "/drying-shifts/{id}",
    operation_id = "drying_shift_update",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The shift's id")),
    request_body(
        content = UpdateShiftBody,
        description = "Only the fields that change: `operator_user_id`, `helper_name`, `product_id`, and `notes` (`null` clears the last three); the dryer, date, and period never change, and any other field answers 400"
    ),
    responses(
        (status = 200, description = "The shift as saved", body = ShiftBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such shift, member, or product in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A product not grain, or a bad text (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateShiftBody>,
) -> Result<Json<ShiftBody>, UseCaseError> {
    let response = usecases
        .update_shift
        .handle(
            &actor,
            UpdateShiftRequest {
                id,
                operator_user_id: body.operator_user_id,
                helper_name: body.helper_name,
                product_id: body.product_id,
                notes: body.notes,
            },
        )
        .await?;
    Ok(shift_body(response))
}

#[utoipa::path(
    delete,
    path = "/drying-shifts/{id}",
    operation_id = "drying_shift_remove",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The shift's id")),
    responses(
        (status = 200, description = "The shift removed, with its readings", body = ShiftBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such shift not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ShiftBody>, UseCaseError> {
    let response = usecases
        .remove_shift
        .handle(&actor, RemoveShiftRequest { id })
        .await?;
    Ok(shift_body(response))
}

#[utoipa::path(
    post,
    path = "/drying-shifts/{id}/purge",
    operation_id = "drying_shift_purge",
    tag = "drying",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The shift's id")),
    responses(
        (status = 200, description = "The shift as it was before it was deleted for good with its readings", body = ShiftBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such shift in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ShiftBody>, UseCaseError> {
    let response = usecases
        .purge_shift
        .handle(&actor, PurgeShiftRequest { id })
        .await?;
    Ok(shift_body(response))
}

#[utoipa::path(
    post,
    path = "/drying-shifts/{id}/readings",
    operation_id = "drying_reading_add",
    tag = "drying",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The shift's id")),
    request_body(
        content = ReadingBody,
        description = "A slot of the shift's half-hour grid, not beyond the next slot after now, and at least one value"
    ),
    responses(
        (status = 200, description = "The shift with the reading in its place", body = ShiftBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:create`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such shift or silo in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A reading on that slot (`reading_exists`), or a change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A time off the grid, outside the shift, or beyond the next slot, a bad value or none, or a removed silo (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn add_reading(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReadingBody>,
) -> Result<Json<ShiftBody>, UseCaseError> {
    let response = usecases
        .add_reading
        .handle(
            &actor,
            AddReadingRequest {
                shift_id: id,
                read_at: body.read_at,
                values: body.values(),
            },
        )
        .await?;
    Ok(shift_body(response))
}

#[utoipa::path(
    patch,
    path = "/drying-shifts/{id}/readings/{reading_id}",
    operation_id = "drying_reading_update",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(ReadingPath),
    request_body(
        content = UpdateReadingBody,
        description = "Only the fields that change; `read_at` moves the reading to a free slot; `null` clears a value; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The shift with the reading changed", body = ShiftBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such shift, reading, or silo in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A reading on that slot (`reading_exists`), or a change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A time off the grid, outside the shift, or beyond the next slot, a bad value or none, or a removed silo (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update_reading(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(path): ApiPath<ReadingPath>,
    ApiJson(body): ApiJson<UpdateReadingBody>,
) -> Result<Json<ShiftBody>, UseCaseError> {
    let response = usecases
        .update_reading
        .handle(
            &actor,
            UpdateReadingRequest {
                shift_id: path.id,
                reading_id: path.reading_id,
                read_at: body.read_at,
                moisture_in: body.moisture_in,
                moisture_out: body.moisture_out,
                temperatures: body.temperatures,
                silo_id: body.silo_id,
            },
        )
        .await?;
    Ok(shift_body(response))
}

#[utoipa::path(
    delete,
    path = "/drying-shifts/{id}/readings/{reading_id}",
    operation_id = "drying_reading_remove",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(ReadingPath),
    responses(
        (status = 200, description = "The shift without the reading; its slot is empty again", body = ShiftBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `drying_shift:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such shift or reading in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_reading(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(path): ApiPath<ReadingPath>,
) -> Result<Json<ShiftBody>, UseCaseError> {
    let response = usecases
        .remove_reading
        .handle(
            &actor,
            RemoveReadingRequest {
                shift_id: path.id,
                reading_id: path.reading_id,
            },
        )
        .await?;
    Ok(shift_body(response))
}
