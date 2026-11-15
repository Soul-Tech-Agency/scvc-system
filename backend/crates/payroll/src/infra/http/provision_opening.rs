use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::usecases::employee_names::EmployeeNames;
use crate::application::usecases::provision_opening::list::ListProvisionOpeningsRequest;
use crate::application::usecases::provision_opening::set::SetProvisionOpeningRequest;
use crate::application::usecases::provision_opening::update::UpdateProvisionOpeningRequest;
use crate::enterprise::entities::provision_opening::ProvisionOpening;

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetOpeningBody {
    employee_id: Uuid,
    #[schema(example = "vacation_due")]
    kind: String,
    #[schema(example = "2026-11-01")]
    as_of: NaiveDate,
    #[schema(example = 386_667)]
    amount: i64,
    document_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateOpeningBody {
    as_of: Option<NaiveDate>,
    amount: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    document_id: Option<Option<Uuid>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpeningData {
    id: Uuid,
    employee_id: Uuid,
    /// The employee's name; null when the partner was purged (LGPD).
    #[schema(required = true)]
    employee_name: Option<String>,
    /// True when the person's record is gone: show "Funcionário removido".
    employee_purged: bool,
    kind: String,
    as_of: NaiveDate,
    amount: i64,
    #[schema(required = true)]
    document_id: Option<Uuid>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

impl OpeningData {
    fn new(opening: &ProvisionOpening, partner_id: Option<Uuid>, names: &EmployeeNames) -> Self {
        Self {
            id: opening.id(),
            employee_id: opening.employee_id(),
            employee_name: partner_id.and_then(|partner_id| names.name(partner_id)),
            employee_purged: partner_id.is_none_or(|partner_id| names.purged(partner_id)),
            kind: opening.kind().as_str().to_string(),
            as_of: opening.as_of().first_day(),
            amount: opening.amount(),
            document_id: opening.document_id(),
            created_by: opening.created_by(),
            created_at: opening.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpeningBody {
    data: OpeningData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpeningListBody {
    data: Vec<OpeningData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OpeningQuery {
    employee_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

#[utoipa::path(
    get,
    path = "/payroll/provision-openings",
    operation_id = "payroll_provision_opening_list",
    tag = "payroll",
    security(("session" = [])),
    params(OpeningQuery),
    responses(
        (status = 200, description = "The live opening balances", body = OpeningListBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<OpeningQuery>,
) -> Result<Json<OpeningListBody>, UseCaseError> {
    let response = usecases
        .list_openings
        .handle(
            &actor,
            ListProvisionOpeningsRequest {
                employee_id: query.employee_id,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(&actor, response.partners.values().copied())
        .await?;
    Ok(Json(OpeningListBody {
        data: response
            .data
            .iter()
            .map(|opening| {
                let partner_id = response.partners.get(&opening.employee_id()).copied();
                OpeningData::new(opening, partner_id, &names)
            })
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/provision-openings",
    operation_id = "payroll_provision_opening_set",
    tag = "payroll",
    security(("session" = [])),
    request_body = SetOpeningBody,
    responses(
        (status = 201, description = "The opening; an earlier one of the same employee and kind is superseded", body = OpeningBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee or document in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Set at the same time by someone else (`opening_changed`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`)", body = ErrorBody),
    )
)]
pub async fn set(
    State(usecases): PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<SetOpeningBody>,
) -> Result<(StatusCode, Json<OpeningBody>), UseCaseError> {
    let response = usecases
        .set_opening
        .handle(
            &actor,
            SetProvisionOpeningRequest {
                employee_id: body.employee_id,
                kind: body.kind,
                as_of: body.as_of,
                amount: body.amount,
                document_id: body.document_id,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(&actor, response.partner_id)
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(OpeningBody {
            data: OpeningData::new(&response.data, response.partner_id, &names),
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/payroll/provision-openings/{id}",
    operation_id = "payroll_provision_opening_update",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = UpdateOpeningBody,
    responses(
        (status = 200, description = "The replacement opening (supersession)", body = OpeningBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live opening (`not_found`)", body = ErrorBody),
        (status = 409, description = "Set at the same time by someone else (`opening_changed`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<UpdateOpeningBody>,
) -> Result<Json<OpeningBody>, UseCaseError> {
    let response = usecases
        .update_opening
        .handle(
            &actor,
            UpdateProvisionOpeningRequest {
                id: path.id,
                as_of: body.as_of,
                amount: body.amount,
                document_id: body.document_id,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(&actor, response.partner_id)
        .await?;
    Ok(Json(OpeningBody {
        data: OpeningData::new(&response.data, response.partner_id, &names),
    }))
}
