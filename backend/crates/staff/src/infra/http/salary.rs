use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::StaffState;
use super::error::StaffError;
use crate::application::ports::finance_directory::DirectorySalaryPayment;
use crate::application::usecases::salary::edit_amount::EditSalaryLaunchAmountRequest;
use crate::application::usecases::salary::launches::{ListSalaryLaunchesRequest, failure_message};
use crate::application::usecases::salary::preview::SalaryPreviewRequest;
use crate::application::usecases::salary::resume::ResumeSalaryLaunchesRequest;
use crate::application::usecases::salary::stop::StopSalaryLaunchesRequest;
use crate::enterprise::entities::salary_launch::{SalaryLaunch, SalaryLaunchStatus};
use crate::enterprise::services::salary_raise::PaidAtOldAmount;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{SalaryDueRule, partial_days, worked_days};
use crate::enterprise::value_objects::salary_stops::SalaryStops;

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SalaryDueRuleData {
    /// Registrado: the 5th business day (Monday to Saturday, no national holidays).
    FifthBusinessDay,
    /// PJ: `pay_day` of each month, kept as is.
    FixedDay,
}

impl From<SalaryDueRule> for SalaryDueRuleData {
    fn from(rule: SalaryDueRule) -> Self {
        match rule {
            SalaryDueRule::FifthBusinessDay => Self::FifthBusinessDay,
            SalaryDueRule::FixedDay(_) => Self::FixedDay,
        }
    }
}

/// `pending` = requested (also while a withdrawal waits for finance's answer),
/// `failed` = rejected, `canceling` = withdrawing, `canceled` = withdrawn,
/// `kept` = the cancellation was refused (paid).
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SalaryLaunchStatusData {
    Pending,
    Launched,
    Failed,
    Canceling,
    Canceled,
    Kept,
}

impl From<SalaryLaunchStatus> for SalaryLaunchStatusData {
    fn from(status: SalaryLaunchStatus) -> Self {
        match status {
            SalaryLaunchStatus::Requested => Self::Pending,
            SalaryLaunchStatus::Launched => Self::Launched,
            SalaryLaunchStatus::Rejected => Self::Failed,
            SalaryLaunchStatus::Withdrawing => Self::Canceling,
            SalaryLaunchStatus::Withdrawn => Self::Canceled,
            SalaryLaunchStatus::Kept => Self::Kept,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LaunchedMonthData {
    /// `yyyy-mm`: the month the payable is due in.
    #[schema(example = "2026-11")]
    due_month: String,
    /// `yyyy-mm`: the month the salary is of (the month before the due month).
    #[schema(example = "2026-10")]
    reference_month: String,
    due_on: NaiveDate,
    status: SalaryLaunchStatusData,
}

impl LaunchedMonthData {
    pub fn new(launch: &SalaryLaunch) -> Self {
        Self {
            due_month: launch.due_month().label(),
            reference_month: launch.reference_month().label(),
            due_on: launch.due_on(),
            status: launch.status().into(),
        }
    }
}

/// A reference month already paid for less than the new amount (AC-47).
#[derive(Debug, Serialize, ToSchema)]
pub struct PaidMonthData {
    /// `yyyy-mm`.
    #[schema(example = "2026-10")]
    reference_month: String,
    /// Cents; `null` when several salaries exist for the month.
    #[schema(required = true, example = 100_000)]
    paid_amount: Option<i64>,
    /// Cents, above zero; `null` when several salaries exist for the month.
    #[schema(required = true, example = 20_000)]
    missing_amount: Option<i64>,
    /// An automatic and a manual salary exist for the month: ask the clerk to check.
    several_salaries: bool,
}

/// The months already paid at the old amount after a raise (AC-47), shown once.
#[derive(Debug, Serialize, ToSchema)]
pub struct PaidAtOldAmountData {
    /// Oldest first.
    months: Vec<PaidMonthData>,
    /// Cents: the sum of the non-null `missing_amount`.
    #[schema(example = 40_000)]
    total_missing: i64,
}

impl From<&PaidAtOldAmount> for PaidAtOldAmountData {
    fn from(list: &PaidAtOldAmount) -> Self {
        Self {
            months: list
                .months
                .iter()
                .map(|month| PaidMonthData {
                    reference_month: month.reference_month.label(),
                    paid_amount: month.paid_amount,
                    missing_amount: month.missing_amount,
                    several_salaries: month.several_salaries,
                })
                .collect(),
            total_missing: list.total_missing,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryLaunchData {
    id: Uuid,
    #[schema(example = "2026-11")]
    due_month: String,
    #[schema(example = "2026-10")]
    reference_month: String,
    #[schema(example = 250_000)]
    amount: i64,
    due_on: NaiveDate,
    category_id: Uuid,
    status: SalaryLaunchStatusData,
    /// While `failed`: `partner_not_employee`, `not_found`, `category_kind_mismatch`, `invalid`, `salary_deductions_exceed`, `another_salary_paid`, `waiting_cancellation`, `other_record_salary`. While `canceling`:
    /// `period_closed` when the cancellation waits for the reopen of a closed month.
    #[schema(required = true)]
    failure_code: Option<String>,
    #[schema(required = true)]
    failure_message: Option<String>,
    /// `terminated`, `removed` or `stopped` once a withdrawal was asked; `replaced_by_manual` when
    /// finance canceled the launch because a manual Salário of that month was registered.
    #[schema(required = true, example = "terminated")]
    cancel_reason: Option<String>,
    /// Cents: the amount an asked raise will give the payable, until finance answers (`null`
    /// when no change is pending).
    #[schema(required = true, example = 270_000)]
    pending_amount: Option<i64>,
    /// The days it pays, when the admission month is proportional (admission to the month's
    /// end, of the days of `reference_month`); `null` on a full month.
    #[schema(example = 11)]
    worked_days: Option<i16>,
    /// Cents: what the salary gives for this month, when its amount was edited by hand; a
    /// raise changes it and leaves the amount. `null` on a month that wasn't edited.
    #[schema(example = 250_000)]
    scheduled_amount: Option<i64>,
    #[schema(required = true)]
    employee_payment_id: Option<Uuid>,
    /// `registered` or `canceled` (a clerk may cancel it in finance).
    #[schema(required = true)]
    payment_status: Option<String>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    /// As finance's titles: `open`, `partial`, `settled`.
    #[schema(required = true)]
    title_status: Option<String>,
    #[schema(required = true)]
    open_amount: Option<i64>,
    #[schema(required = true)]
    title_next_due_on: Option<NaiveDate>,
    #[schema(required = true)]
    title_overdue: Option<bool>,
    attempts: i32,
    created_at: DateTime<Utc>,
}

impl SalaryLaunchData {
    fn new(launch: &SalaryLaunch, payment: Option<&DirectorySalaryPayment>) -> Self {
        let refused = launch
            .rejection_code()
            .filter(|_| launch.status() == SalaryLaunchStatus::Rejected);
        let held = launch
            .rejection_code()
            .filter(|_| launch.status() == SalaryLaunchStatus::Withdrawing && launch.is_held());
        // The employee is visible (not removed), so a withdrawal came from a termination or a stop;
        // a `withdrawn` row nobody asked to withdraw was replaced by a manual Salário (S1b).
        let cancel_reason = launch.cancel_reason().map(str::to_string);
        Self {
            id: launch.id(),
            due_month: launch.due_month().label(),
            reference_month: launch.reference_month().label(),
            amount: launch.amount(),
            due_on: launch.due_on(),
            category_id: launch.category_id(),
            status: launch.status().into(),
            failure_code: refused.or(held).map(str::to_string),
            failure_message: refused.map(|code| failure_message(code).to_string()),
            cancel_reason,
            pending_amount: launch.pending_amount(),
            worked_days: launch
                .worked_days()
                .and_then(|days| partial_days(launch.reference_month(), days)),
            scheduled_amount: launch.scheduled_amount(),
            employee_payment_id: launch.employee_payment_id(),
            payment_status: payment.map(|payment| payment.payment_status.clone()),
            title_id: launch.title_id(),
            title_status: payment.and_then(|payment| payment.title_status.clone()),
            open_amount: payment.and_then(|payment| payment.open_amount),
            title_next_due_on: payment.and_then(|payment| payment.title_next_due_on),
            title_overdue: payment.and_then(|payment| payment.title_overdue),
            attempts: launch.attempts(),
            created_at: launch.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryStopData {
    /// The first reference month not launched.
    #[schema(example = "2026-11")]
    first_month: String,
    /// The last one; `null` until the launches are resumed.
    #[schema(required = true, example = "2026-12")]
    last_month: Option<String>,
    #[schema(example = "Afastado")]
    reason: String,
}

fn stops_data(stops: &SalaryStops) -> Vec<SalaryStopData> {
    stops
        .rows()
        .iter()
        .map(|stop| SalaryStopData {
            first_month: stop.first.label(),
            last_month: stop.last.map(Month::label),
            reason: stop.reason.clone(),
        })
        .collect()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryLaunchListBody {
    data: Vec<SalaryLaunchData>,
    /// The months a member stopped launching, oldest first.
    stops: Vec<SalaryStopData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SalaryLaunchListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/employees/{id}/salary-launches",
    operation_id = "staff_employee_salary_launches",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id"), SalaryLaunchListQuery),
    responses(
        (status = 200, description = "The employee's launched salary months, newest due month first, with the payment and payable finance holds for each", body = SalaryLaunchListBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:read` or `employee_payment:read` (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed; also to an employee without `employee:read` (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn launches(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<SalaryLaunchListQuery>,
) -> Result<Json<SalaryLaunchListBody>, StaffError> {
    let response = usecases
        .list_salary_launches
        .handle(
            &actor,
            ListSalaryLaunchesRequest {
                employee_id: id,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(SalaryLaunchListBody {
        data: response
            .data
            .iter()
            .map(|launch| SalaryLaunchData::new(launch, response.payments.get(&launch.id())))
            .collect(),
        stops: stops_data(&response.stops),
        meta: response.meta,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EditSalaryLaunchAmountBody {
    /// Cents.
    #[schema(example = 200_000)]
    amount: Option<i64>,
    /// At least 3 characters.
    #[schema(example = "Faltas de novembro")]
    reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryLaunchBody {
    data: SalaryLaunchData,
}

#[utoipa::path(
    put,
    path = "/employees/{id}/salary-launches/{launch_id}/amount",
    operation_id = "staff_employee_salary_launch_edit_amount",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The employee's id"),
        ("launch_id" = Uuid, Path, description = "The launched month's id"),
    ),
    request_body = EditSalaryLaunchAmountBody,
    responses(
        (status = 200, description = "The month, with `pending_amount` until finance answers", body = SalaryLaunchBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:read`, `employee_payment:read` or `employee_payment:create` (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such employee, or launch of this employee, in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The month is still being launched or changed (`salary_launch_pending`), or the employee changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The payable has a settlement (`salary_launch_settled`), the month was canceled or never launched (`salary_launch_not_editable`), or invalid data (`invalid`, with `field`: `amount`, `reason`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn edit_amount(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath((employee_id, launch_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<EditSalaryLaunchAmountBody>,
) -> Result<Json<SalaryLaunchBody>, StaffError> {
    let response = usecases
        .edit_salary_launch_amount
        .handle(
            &actor,
            EditSalaryLaunchAmountRequest {
                employee_id,
                launch_id,
                amount: body.amount,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(SalaryLaunchBody {
        data: SalaryLaunchData::new(&response.data, response.payment.as_ref()),
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StopSalaryLaunchesBody {
    /// The reference month, `yyyy-mm`.
    #[schema(example = "2026-11")]
    month: Option<String>,
    /// `true` stops only `month`; absent or `false`, from it on until resumed.
    #[serde(default)]
    only_this_month: bool,
    /// At least 3 characters.
    #[schema(example = "Afastado")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResumeSalaryLaunchesBody {
    /// The first reference month launched again, `yyyy-mm`.
    #[schema(example = "2027-01")]
    month: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryStopsData {
    stops: Vec<SalaryStopData>,
    /// The reference months a stop takes off Contas a pagar.
    canceled_months: Vec<String>,
    /// The reference months a resume launches now.
    launched_months: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryStopsBody {
    data: SalaryStopsData,
}

fn labels(months: Vec<Month>) -> Vec<String> {
    months.into_iter().map(Month::label).collect()
}

#[utoipa::path(
    post,
    path = "/employees/{id}/salary-launches/stop",
    operation_id = "staff_employee_salary_launches_stop",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body = StopSalaryLaunchesBody,
    responses(
        (status = 200, description = "The stopped months; the ones already launched with no payment are being canceled in finance, the ones with a payment stay", body = SalaryStopsBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:read`, `employee_payment:read` or `employee_payment:create` (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The employee changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The employee has no salary (`salary_not_set`), the month is already stopped (`salary_already_stopped`), or invalid data (`invalid`, with `field`: `month`, `reason`, or `terminated_on` for a punch after the last day)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn stop(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<StopSalaryLaunchesBody>,
) -> Result<Json<SalaryStopsBody>, StaffError> {
    let response = usecases
        .stop_salary_launches
        .handle(
            &actor,
            StopSalaryLaunchesRequest {
                employee_id,
                month: body.month,
                only_this_month: body.only_this_month,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(SalaryStopsBody {
        data: SalaryStopsData {
            stops: stops_data(&response.data),
            canceled_months: labels(response.canceled_months),
            launched_months: Vec::new(),
        },
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/salary-launches/resume",
    operation_id = "staff_employee_salary_launches_resume",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body = ResumeSalaryLaunchesBody,
    responses(
        (status = 200, description = "The months still stopped, all before the one resumed, and the months launched now", body = SalaryStopsBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:read`, `employee_payment:read` or `employee_payment:create` (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The employee changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "No month from this one on is stopped (`salary_not_stopped`), or invalid data (`invalid`, with `field`: `month`, or `terminated_on` for a punch after the last day)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn resume(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(employee_id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ResumeSalaryLaunchesBody>,
) -> Result<Json<SalaryStopsBody>, StaffError> {
    let response = usecases
        .resume_salary_launches
        .handle(
            &actor,
            ResumeSalaryLaunchesRequest {
                employee_id,
                month: body.month,
            },
        )
        .await?;
    Ok(Json(SalaryStopsBody {
        data: SalaryStopsData {
            stops: stops_data(&response.data),
            canceled_months: Vec::new(),
            launched_months: labels(response.launched_months),
        },
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SalaryPreviewQuery {
    /// `registered`, `contractor` or `day_laborer` (no months).
    #[param(example = "registered")]
    kind: Option<String>,
    /// Required for `contractor`.
    #[param(minimum = 1, maximum = 28)]
    pay_day: Option<i64>,
    #[param(example = "2026-11-04")]
    admitted_on: Option<NaiveDate>,
    /// On the edit page: keeps his salary start and leaves out the months already launched.
    /// With an `admitted_on` before his own, `previous_month` covers the months it opens.
    employee_id: Option<Uuid>,
    /// On register: the person, so a reference month finance already paid moves the start
    /// to next month (Erratum 4).
    partner_id: Option<Uuid>,
    /// The answer about `previous_month`, as it will be saved; absent previews already paid.
    previous_month_paid: Option<bool>,
}

/// The salary already past its due date that the change would launch and finance has no
/// payment for: ask whether it was paid before saving.
#[derive(Debug, Serialize, ToSchema)]
pub struct PreviousMonthData {
    /// `yyyy-mm`: the first month; before `reference_month` only when an admission moved back
    /// opens more than one.
    #[schema(example = "2026-10")]
    since_reference_month: String,
    /// `yyyy-mm`: the last month, due on `due_on`.
    #[schema(example = "2026-10")]
    reference_month: String,
    due_on: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PreviewMonthData {
    #[schema(example = "2026-11")]
    due_month: String,
    #[schema(example = "2026-10")]
    reference_month: String,
    due_on: NaiveDate,
    overdue: bool,
    /// The days the month pays, when it is the admission month and proportional: the salary
    /// times `worked_days`, over the days of `reference_month`, half up to the cent; `null`
    /// on a full month.
    #[schema(example = 11)]
    worked_days: Option<i16>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryPreviewData {
    today: NaiveDate,
    months: Vec<PreviewMonthData>,
    /// `yyyy-mm`: the reference months left out of `months` because finance already has a
    /// salary of the person in them.
    #[schema(example = json!(["2026-11"]))]
    already_in_finance: Vec<String>,
    /// `yyyy-mm`: the salary already paid in finance, so the launches start next month
    /// ("11/2026 já pago manualmente"); `null` otherwise.
    #[schema(required = true, example = "2026-10")]
    paid_reference_month: Option<String>,
    /// `null` when there is nothing to ask.
    #[schema(required = true)]
    previous_month: Option<PreviousMonthData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryPreviewBody {
    data: SalaryPreviewData,
}

#[utoipa::path(
    get,
    path = "/employees/salary-preview",
    operation_id = "staff_employee_salary_preview",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(SalaryPreviewQuery),
    responses(
        (status = 200, description = "The months the salary would launch now, with their due dates (Brasília's today); nothing is saved", body = SalaryPreviewBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:create` or `employee:update`, or `employee_payment:read` (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such `employee_id` in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid `kind`, `pay_day` or `admitted_on` (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(usecases): StaffState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SalaryPreviewQuery>,
) -> Result<Json<SalaryPreviewBody>, StaffError> {
    let response = usecases
        .salary_preview
        .handle(
            &actor,
            SalaryPreviewRequest {
                kind: query.kind,
                pay_day: query.pay_day,
                admitted_on: query.admitted_on,
                employee_id: query.employee_id,
                partner_id: query.partner_id,
                previous_month_paid: query.previous_month_paid,
            },
        )
        .await?;
    let today = response.today;
    let admitted_on = response.admitted_on;
    let paid_reference_month = response.paid_reference_month.map(|month| month.label());
    Ok(Json(SalaryPreviewBody {
        data: SalaryPreviewData {
            today,
            months: response
                .months
                .into_iter()
                .map(|month| PreviewMonthData {
                    due_month: month.due_month.label(),
                    reference_month: month.reference_month.label(),
                    due_on: month.due_on,
                    overdue: month.due_on < today,
                    worked_days: partial_days(
                        month.reference_month,
                        worked_days(month.reference_month, admitted_on, None),
                    ),
                })
                .collect(),
            already_in_finance: response
                .already_in_finance
                .into_iter()
                .map(|month| month.label())
                .collect(),
            paid_reference_month,
            previous_month: response.previous_month.map(|month| PreviousMonthData {
                since_reference_month: month.since.label(),
                reference_month: month.reference_month.label(),
                due_on: month.due_on,
            }),
        },
    }))
}
