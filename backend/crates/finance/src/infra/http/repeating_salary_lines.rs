//! What is added to and taken off an employee's automatic salary every month (FOL F5).

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::employee_payment::repeating_lines::{
    GetRepeatingLinesRequest, GetRepeatingLinesUseCase, RepeatingLineRequest,
    SetRepeatingLinesRequest, SetRepeatingLinesUseCase,
};
use crate::enterprise::entities::repeating_salary_lines::{
    RepeatingLine, RepeatingSalaryLines, RepeatingValue,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatingLineData {
    #[schema(example = "Plano de saúde")]
    name: String,
    /// `add` or `deduct`
    #[schema(example = "deduct")]
    kind: String,
    /// Cents; `null` when the line is a `rate`
    #[schema(required = true, example = 5_000)]
    amount: Option<i64>,
    /// A percentage of the gross salary; `null` when the line is an `amount`
    #[schema(required = true, example = "7.50")]
    rate: Option<String>,
    #[schema(required = true)]
    notes: Option<String>,
    /// The last month the line repeats; `null` while it has no end
    #[schema(required = true, example = "2026-12")]
    last_month: Option<String>,
}

impl From<&RepeatingLine> for RepeatingLineData {
    fn from(line: &RepeatingLine) -> Self {
        let (amount, rate) = match line.value {
            RepeatingValue::Amount(amount) => (Some(amount), None),
            RepeatingValue::Rate(rate) => (None, Some(rate.as_decimal())),
        };
        Self {
            name: line.name.clone(),
            kind: line.kind.as_str().to_string(),
            amount,
            rate,
            notes: line.notes.clone(),
            last_month: line
                .last_month
                .map(|month| month.format("%Y-%m").to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatingPeriodData {
    #[schema(example = "2026-10")]
    first_month: String,
    /// The lines that hold from `first_month` until the next period; empty when nothing repeats
    lines: Vec<RepeatingLineData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatingSalaryLinesData {
    employee_id: Uuid,
    /// 0 while nothing was ever set
    #[schema(example = 1)]
    version: i64,
    /// Oldest first
    periods: Vec<RepeatingPeriodData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatingSalaryLinesBody {
    data: RepeatingSalaryLinesData,
}

impl From<RepeatingSalaryLines> for RepeatingSalaryLinesBody {
    fn from(set: RepeatingSalaryLines) -> Self {
        Self {
            data: RepeatingSalaryLinesData {
                employee_id: set.employee_id(),
                version: set.version(),
                periods: set
                    .periods()
                    .iter()
                    .map(|period| RepeatingPeriodData {
                        first_month: period.first_month.format("%Y-%m").to_string(),
                        lines: period.lines.iter().map(Into::into).collect(),
                    })
                    .collect(),
            },
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RepeatingLineBody {
    #[schema(example = "Plano de saúde")]
    name: String,
    /// `add` or `deduct`
    #[schema(example = "deduct")]
    kind: String,
    /// Cents; the line has it or `rate`
    #[schema(example = 5_000)]
    amount: Option<i64>,
    /// A percentage of the gross salary with up to 2 decimals, always typed: the system suggests
    /// none
    #[schema(example = "7.50")]
    rate: Option<String>,
    notes: Option<String>,
    /// The last month the line repeats; without it, it has no end
    #[schema(example = "2026-12")]
    last_month: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetRepeatingSalaryLinesBody {
    /// The `version` the lines were typed over
    #[schema(example = 0)]
    version: i64,
    /// The lines hold from this month on, in the place of everything set for it and later
    #[schema(example = "2026-10")]
    first_month: String,
    lines: Vec<RepeatingLineBody>,
}

#[utoipa::path(
    get,
    path = "/repeating-salary-lines/{employee_id}",
    operation_id = "finance_repeating_salary_lines_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("employee_id" = Uuid, Path, description = "The employee's partner id")),
    responses(
        (status = 200, description = "What is added to and taken off this employee's automatic salary every month; no period while nothing was set", body = RepeatingSalaryLinesBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
) -> Result<Json<RepeatingSalaryLinesBody>, UseCaseError> {
    let response = GetRepeatingLinesUseCase::new(finance.repositories.clone())
        .handle(&actor, GetRepeatingLinesRequest { employee_id })
        .await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/repeating-salary-lines/{employee_id}",
    operation_id = "finance_repeating_salary_lines_set",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("employee_id" = Uuid, Path, description = "The employee's partner id")),
    request_body = SetRepeatingSalaryLinesBody,
    responses(
        (status = 200, description = "The lines saved, and applied to the automatic salaries launched already from `first_month` on that have no settlement", body = RepeatingSalaryLinesBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:create` or `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such person in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The lines changed since `version` was read, and nothing was saved (`conflict`)", body = ErrorBody),
        (status = 422, description = "The person isn't an employee (`partner_not_employee`), a launched month would be left with less than one cent to pay (`salary_deductions_exceed`, the message names the month), `first_month` or a month whose launched salary would change is closed in the financeiro (`period_closed`, nothing saved), or invalid data (`invalid`, with `field`: `first_month`, `lines`, `name`, `kind`, `amount`, `rate`, `notes`, `last_month`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<SetRepeatingSalaryLinesBody>,
) -> Result<Json<RepeatingSalaryLinesBody>, UseCaseError> {
    let response =
        SetRepeatingLinesUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                SetRepeatingLinesRequest {
                    employee_id,
                    version: body.version,
                    first_month: body.first_month,
                    lines: body
                        .lines
                        .into_iter()
                        .map(|line| RepeatingLineRequest {
                            name: line.name,
                            kind: line.kind,
                            amount: line.amount,
                            rate: line.rate,
                            notes: line.notes,
                            last_month: line.last_month,
                        })
                        .collect(),
                },
            )
            .await?;
    Ok(Json(response.data.into()))
}
