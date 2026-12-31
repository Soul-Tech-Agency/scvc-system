use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::usecases::allocation::ShareRequest;
use crate::application::usecases::allocation::clear::ClearMonthAllocationRequest;
use crate::application::usecases::allocation::list::ListAllocationsRequest;
use crate::application::usecases::allocation::set::SetAllocationRequest;
use crate::enterprise::entities::allocation::AllocationSplit;

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct ShareData {
    cost_center_id: Uuid,
    #[schema(example = 6000)]
    share: i32,
}

fn shares(split: &AllocationSplit) -> Vec<ShareData> {
    split
        .shares()
        .iter()
        .map(|share| ShareData {
            cost_center_id: share.cost_center_id,
            share: share.share,
        })
        .collect()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetAllocationBody {
    #[schema(example = "default")]
    scope: String,
    #[schema(example = "2026-11-01")]
    valid_from: NaiveDate,
    lines: Vec<ShareData>,
    /// What the list of the month `valid_from` gave for this employee, `null` included:
    /// `default_allocation_id` for the scope `default`, `allocation_id` for `month`. With another
    /// one now, 409. Without the field nothing is checked, and the last save wins.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    expected_allocation_id: Option<Option<Uuid>>,
}

fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<Uuid>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkAllocationBody {
    employee_ids: Vec<Uuid>,
    #[schema(example = "default")]
    scope: String,
    #[schema(example = "2026-11-01")]
    valid_from: NaiveDate,
    lines: Vec<ShareData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AllocationRowData {
    employee_id: Uuid,
    partner_id: Uuid,
    #[schema(required = true)]
    employee_name: Option<String>,
    employee_purged: bool,
    #[schema(example = "fallback")]
    source: String,
    pending: bool,
    /// The recorded division in effect, `null` when the cost goes by the sector or to
    /// Administrativo. A `month` save sends it back in `expected_allocation_id`.
    #[schema(required = true)]
    allocation_id: Option<Uuid>,
    /// The default in effect, also in a month with a division of its own, or `null`. A `default`
    /// save sends it back in `expected_allocation_id`.
    #[schema(required = true)]
    default_allocation_id: Option<Uuid>,
    lines: Vec<ShareData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AllocationListBody {
    data: Vec<AllocationRowData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AllocationSetData {
    id: Uuid,
    employee_id: Uuid,
    scope: String,
    valid_from: NaiveDate,
    lines: Vec<ShareData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AllocationSetBody {
    data: Vec<AllocationSetData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AllocationQuery {
    #[param(example = "2026-10-01")]
    competence: NaiveDate,
    pending: Option<bool>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct EmployeePath {
    employee_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct MonthPath {
    employee_id: Uuid,
    competence: NaiveDate,
}

fn request(employee_ids: Vec<Uuid>, body: SetAllocationBody) -> SetAllocationRequest {
    SetAllocationRequest {
        employee_ids,
        scope: body.scope,
        valid_from: body.valid_from,
        lines: body
            .lines
            .into_iter()
            .map(|line| ShareRequest {
                cost_center_id: line.cost_center_id,
                share: line.share,
            })
            .collect(),
        expected: body.expected_allocation_id,
    }
}

async fn set(
    usecases: PayrollState,
    actor: Actor,
    request: SetAllocationRequest,
) -> Result<(StatusCode, Json<AllocationSetBody>), UseCaseError> {
    let State(usecases) = usecases;
    let response = usecases.set_allocation.handle(&actor, request).await?;
    Ok((
        StatusCode::CREATED,
        Json(AllocationSetBody {
            data: response
                .data
                .iter()
                .map(|allocation| AllocationSetData {
                    id: allocation.id(),
                    employee_id: allocation.employee_id(),
                    scope: allocation.scope().as_str().to_string(),
                    valid_from: allocation.valid_from().first_day(),
                    lines: shares(allocation.split()),
                })
                .collect(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/payroll/allocations",
    operation_id = "payroll_allocation_list",
    tag = "payroll",
    security(("session" = [])),
    params(AllocationQuery),
    responses(
        (status = 200, description = "Each employee active in the competência with the split in effect, its `source` (`month`, `default`, `employee_field`, `fallback`) and the derived `pending`", body = AllocationListBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<AllocationQuery>,
) -> Result<Json<AllocationListBody>, UseCaseError> {
    let response = usecases
        .list_allocations
        .handle(
            &actor,
            ListAllocationsRequest {
                competence: query.competence,
                pending: query.pending,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(&actor, response.data.iter().map(|row| row.partner_id))
        .await?;
    Ok(Json(AllocationListBody {
        data: response
            .data
            .iter()
            .map(|row| AllocationRowData {
                employee_id: row.employee_id,
                partner_id: row.partner_id,
                employee_name: names.name(row.partner_id),
                employee_purged: names.purged(row.partner_id),
                source: row.effective.source.as_str().to_string(),
                pending: row.effective.pending,
                allocation_id: row.effective.allocation_id,
                default_allocation_id: row.default_allocation_id,
                lines: shares(&row.effective.split),
            })
            .collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/payroll/allocations/{employee_id}",
    operation_id = "payroll_allocation_set",
    tag = "payroll",
    security(("session" = [])),
    params(EmployeePath),
    request_body = SetAllocationBody,
    responses(
        (status = 201, description = "The new split; the earlier one of the same scope and month is superseded", body = AllocationSetBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee or cost center (`not_found`)", body = ErrorBody),
        (status = 409, description = "`expected_allocation_id` was sent and the division is another one now (`allocation_changed`)", body = ErrorBody),
        (status = 422, description = "Not 100% (`allocation_sum`), a default before this month (`invalid`, `valid_from`), invalid data (`invalid`), or its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn put(
    state: PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<EmployeePath>,
    ApiJson(body): ApiJson<SetAllocationBody>,
) -> Result<(StatusCode, Json<AllocationSetBody>), UseCaseError> {
    set(state, actor, request(vec![path.employee_id], body)).await
}

#[utoipa::path(
    post,
    path = "/payroll/allocations/bulk",
    operation_id = "payroll_allocation_bulk",
    tag = "payroll",
    security(("session" = [])),
    request_body = BulkAllocationBody,
    responses(
        (status = 201, description = "The same split set on every employee, in one transaction", body = AllocationSetBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "An employee or cost center not found (`not_found`)", body = ErrorBody),
        (status = 422, description = "As the single split, or no or over 500 employees (`invalid`)", body = ErrorBody),
    )
)]
pub async fn bulk(
    state: PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<BulkAllocationBody>,
) -> Result<(StatusCode, Json<AllocationSetBody>), UseCaseError> {
    let split = SetAllocationBody {
        scope: body.scope,
        valid_from: body.valid_from,
        lines: body.lines,
        expected_allocation_id: None,
    };
    set(state, actor, request(body.employee_ids, split)).await
}

#[utoipa::path(
    delete,
    path = "/payroll/allocations/{employee_id}/months/{competence}",
    operation_id = "payroll_allocation_clear_month",
    tag = "payroll",
    security(("session" = [])),
    params(MonthPath),
    responses(
        (status = 204, description = "The month override is superseded; the month falls back to the default"),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No override for that month (`not_found`)", body = ErrorBody),
        (status = 422, description = "Its month is closed in the financeiro (`period_closed`, with `month`)", body = ErrorBody),
    )
)]
pub async fn clear_month(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<MonthPath>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .clear_allocation
        .handle(
            &actor,
            ClearMonthAllocationRequest {
                employee_id: path.employee_id,
                competence: path.competence,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
