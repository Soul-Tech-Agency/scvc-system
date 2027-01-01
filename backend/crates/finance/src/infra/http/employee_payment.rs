use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, PeriodScope, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, TitleSummaryData};
use super::input_purchase::PaidFromBody;
use crate::application::ports::salary_launch_directory::SalaryLaunchDirectory;
use crate::application::usecases::Labels;
use crate::application::usecases::employee_payment::advance_carries::{
    AdvanceCarries, AdvanceCarry, AdvancePart, OtherMonthAdvance,
};
use crate::application::usecases::employee_payment::advance_split::{
    AdvanceSplit, AdvanceSplitRequest, AdvanceSplitUseCase, NoDeduction,
};
use crate::application::usecases::employee_payment::cancel::{
    CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::deduct_advances::{
    DeductAdvancesRequest, DeductAdvancesUseCase,
};
use crate::application::usecases::employee_payment::get::{
    GetEmployeePaymentRequest, GetEmployeePaymentUseCase,
};
use crate::application::usecases::employee_payment::list::{
    ListEmployeePaymentsRequest, ListEmployeePaymentsUseCase,
};
use crate::application::usecases::employee_payment::month_salary::{
    MonthSalary, MonthSalaryRequest, MonthSalaryUseCase,
};
use crate::application::usecases::employee_payment::register::{
    RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase, SalaryDuplicate,
    SalaryDuplicateOutcome,
};
use crate::application::usecases::employee_payment::set_salary_lines::{
    SalaryLineRequest, SetSalaryLinesRequest, SetSalaryLinesUseCase,
};
use crate::application::usecases::employee_payment::summary::{
    EmployeeMonth, EmployeePaymentSummaryRequest, EmployeePaymentSummaryUseCase,
};
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::value_objects::calendar::{first_of_month, parse_month};
use crate::enterprise::value_objects::salary_line::SalaryLine;

#[derive(Clone)]
pub struct SalaryLaunchHandle(Arc<dyn SalaryLaunchDirectory>);

/// Lets `advance-split` and `month-salary` of a finance router tell who will have an automatic
/// salary. Until `app` calls it, only who had one launched is told that an advance goes on, and no
/// salary is still to come.
pub fn with_salary_launches(router: Router, launches: Arc<dyn SalaryLaunchDirectory>) -> Router {
    router.layer(Extension(SalaryLaunchHandle(launches)))
}

#[derive(Clone)]
pub struct MonthKeyHandle(PreviewKey);

/// Lets `month-salary` of a finance router answer `month_seen` and the registration check it. Until
/// `app` calls it none is answered, and one that is sent is refused.
pub fn with_month_key(router: Router, key: PreviewKey) -> Router {
    router.layer(Extension(MonthKeyHandle(key)))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterEmployeePaymentBody {
    employee_id: Uuid,
    #[schema(value_type = String, example = "salary")]
    kind: Option<String>,
    #[schema(value_type = String, example = "2026-09")]
    reference_month: Option<String>,
    #[schema(example = 250_000)]
    amount: i64,
    #[schema(value_type = Option<f64>, example = 4.5)]
    days: Option<Decimal>,
    category_id: Uuid,
    notes: Option<String>,
    #[schema(example = "2026-10-05")]
    due_on: Option<NaiveDate>,
    paid_from: Option<PaidFromBody>,
    /// Required (`true`) to register a `salary` smaller than the automatic one of the month it
    /// cancels, or that cancels any without `employee_payment:read`; also one more `salary` of a
    /// month whose automatic one has any payment
    #[serde(default)]
    confirm_smaller_salary: bool,
    /// Only for a `salary`: the `month_seen` of `GET /employee-payments/month-salary`, refused when the
    /// month's advances or salaries changed since. Without it nothing is compared
    month_seen: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeePaymentData {
    id: Uuid,
    employee_id: Uuid,
    #[schema(required = true, example = "José Pereira")]
    employee_name: Option<String>,
    #[schema(example = "salary")]
    kind: String,
    #[schema(example = "2026-09")]
    reference_month: String,
    amount: i64,
    #[schema(required = true, example = 4.5)]
    days: Option<f64>,
    due_on: NaiveDate,
    category_id: Uuid,
    #[schema(required = true, example = "Salários")]
    category_name: Option<String>,
    #[schema(required = true)]
    notes: Option<String>,
    #[schema(example = "registered")]
    status: String,
    #[schema(example = "manual")]
    origin: String,
    #[schema(required = true)]
    open_amount: Option<i64>,
    #[serde(flatten)]
    title: TitleSummaryData,
    created_at: DateTime<Utc>,
    /// The automatic salary before its `salary_lines` and the advances taken off it; `null` when
    /// it has none
    #[schema(required = true, example = 300_000)]
    gross_amount: Option<i64>,
    /// What this advance took off the month's salary, less than its `amount` when it passes the
    /// salary; `null` when it took nothing off
    #[schema(required = true, example = 50_000)]
    deducted_amount: Option<i64>,
    /// The sum of the month's advances not taken off this automatic salary, with what it could
    /// still take of the ones that go on to other months; 0 when there is none
    #[schema(example = 0)]
    undeducted_advances: i64,
    /// What was added to and taken off this automatic salary, as typed. The advances taken off
    /// are `gross_amount` with these lines, minus `amount`
    salary_lines: Vec<SalaryLineData>,
    /// Changes with every change of the payment; `PUT .../salary-lines` takes it back
    #[schema(example = 0)]
    version: i64,
    /// Only on an advance that goes on to the next automatic salaries
    #[serde(skip_serializing_if = "Option::is_none")]
    advance_carry: Option<AdvanceCarryData>,
    /// What this automatic salary took of the advances of earlier months; the part of its own
    /// month's advances isn't here
    #[schema(required = false)]
    advances_from_other_months: Vec<OtherMonthAdvanceData>,
    /// What the advances taken off this automatic salary, and the others of its month, still had
    /// after it, for the next salaries
    #[schema(required = false, example = 80_001)]
    advances_left: i64,
    /// Of `advances_left`, what no salary took yet: without what later salaries, launched already,
    /// took
    #[schema(required = false, example = 80_001)]
    advances_waiting: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceCarryData {
    /// What each salary took of it, by month, its own month too; on a canceled advance, what the
    /// salaries already paid keep
    deductions: Vec<AdvanceDeductionData>,
    /// What no salary took yet
    #[schema(example = 80_001)]
    waiting_amount: i64,
    /// The month of the `salary` typed by hand that stopped it: `waiting_amount` comes off no
    /// other salary. `null` while it goes on, or with nothing waiting
    #[schema(required = true, example = "2027-01")]
    stopped_by_month: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceDeductionData {
    salary_id: Uuid,
    #[schema(example = "2026-12")]
    month: String,
    #[schema(example = 299_999)]
    amount: i64,
    /// The salary has a payment, so it doesn't change
    paid: bool,
    /// Nobody paid the salary, but its month, or the one it is due in, is closed: it doesn't change
    /// either
    #[schema(required = false)]
    month_closed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OtherMonthAdvanceData {
    advance_id: Uuid,
    /// The advance's month
    #[schema(example = "2026-12")]
    month: String,
    /// What this salary took of it
    #[schema(example = 80_001)]
    amount: i64,
}

impl From<AdvanceCarry> for AdvanceCarryData {
    fn from(carry: AdvanceCarry) -> Self {
        Self {
            deductions: carry.deductions.into_iter().map(Into::into).collect(),
            waiting_amount: carry.waiting_amount,
            stopped_by_month: carry
                .stopped_by_month
                .map(|month| month.format("%Y-%m").to_string()),
        }
    }
}

impl From<AdvancePart> for AdvanceDeductionData {
    fn from(part: AdvancePart) -> Self {
        Self {
            salary_id: part.salary_id,
            month: part.month.format("%Y-%m").to_string(),
            amount: part.amount,
            paid: part.paid,
            month_closed: part.month_closed,
        }
    }
}

impl From<OtherMonthAdvance> for OtherMonthAdvanceData {
    fn from(other: OtherMonthAdvance) -> Self {
        Self {
            advance_id: other.advance_id,
            month: other.month.format("%Y-%m").to_string(),
            amount: other.amount,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryLineData {
    #[schema(example = "INSS")]
    name: String,
    /// `add` or `deduct`
    #[schema(example = "deduct")]
    kind: String,
    #[schema(example = 25_000)]
    amount: i64,
    #[schema(required = true)]
    notes: Option<String>,
    /// It came from the employee's repeating lines, and `PUT .../salary-lines` doesn't change it
    repeating: bool,
    /// The percentage of `gross_amount` that made `amount`; `null` on a fixed amount
    #[schema(required = true, example = "7.50")]
    rate: Option<String>,
}

impl From<&SalaryLine> for SalaryLineData {
    fn from(line: &SalaryLine) -> Self {
        Self {
            name: line.name().to_string(),
            kind: line.kind().as_str().to_string(),
            amount: line.amount(),
            notes: line.notes().map(str::to_string),
            repeating: line.is_repeating(),
            rate: line.rate().map(|rate| rate.as_decimal()),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SalaryLineBody {
    #[schema(example = "INSS")]
    name: String,
    /// `add` or `deduct`
    #[schema(example = "deduct")]
    kind: String,
    /// Cents, always typed: the system suggests no rate
    #[schema(example = 25_000)]
    amount: i64,
    notes: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSalaryLinesBody {
    /// The payment's `version` the lines were typed over
    #[schema(example = 0)]
    version: i64,
    /// Every line typed for the month: they take the place of the ones typed before, and the
    /// repeating ones stay
    lines: Vec<SalaryLineBody>,
}

fn days_number(days: Decimal) -> Option<f64> {
    days.to_f64()
}

impl EmployeePaymentData {
    fn new(payment: &EmployeePayment, labels: &Labels, undeducted_advances: i64) -> Self {
        let title = labels.title_of(payment.id());
        Self {
            id: payment.id(),
            employee_id: payment.employee_id(),
            employee_name: labels.partner(payment.employee_id()).map(str::to_string),
            kind: payment.kind().as_str().to_string(),
            reference_month: payment.reference_month().format("%Y-%m").to_string(),
            amount: payment.amount(),
            days: payment.days().and_then(|days| days_number(days.days())),
            due_on: payment.due_on(),
            category_id: payment.category_id(),
            category_name: labels
                .category(payment.category_id())
                .map(|category| category.name().to_string()),
            notes: payment.notes().map(str::to_string),
            status: payment.status().as_str().to_string(),
            origin: payment.origin().kind().as_str().to_string(),
            open_amount: title.map(|title| title.open_amount()),
            title: TitleSummaryData::of(title, 0, 0, 0),
            created_at: payment.created_at(),
            gross_amount: payment.gross_amount(),
            deducted_amount: payment.deduction().map(|deduction| deduction.amount),
            undeducted_advances,
            salary_lines: payment.lines().iter().map(Into::into).collect(),
            version: payment.version(),
            advance_carry: None,
            advances_from_other_months: Vec::new(),
            advances_left: 0,
            advances_waiting: 0,
        }
    }

    fn with_carries(mut self, payment: &EmployeePayment, carries: &AdvanceCarries) -> Self {
        let salary = carries.of_salary(payment);
        self.advance_carry = carries.of_advance(payment).map(Into::into);
        self.advances_from_other_months = salary
            .from_other_months
            .into_iter()
            .map(Into::into)
            .collect();
        self.advances_left = salary.left;
        self.advances_waiting = salary.waiting;
        self
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeePaymentBody {
    data: EmployeePaymentData,
}

/// What a manual Salário did to the automatic launches of its month (AC-35): `null` unless the
/// payment is a Salário and an automatic launch of that employee and month was registered.
#[derive(Debug, Serialize, ToSchema)]
pub struct SalaryDuplicateData {
    #[schema(example = "2026-10")]
    reference_month: String,
    /// `canceled`: the automatic launches with no settlement were canceled (it wins when both
    /// kinds exist); `warning`: every automatic launch of the month has a settlement, nothing
    /// changed.
    outcome: SalaryDuplicateOutcomeData,
    /// The automatic payments canceled by this registration; empty for `warning`, and empty for a
    /// caller without `employee_payment:read`.
    canceled_payment_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SalaryDuplicateOutcomeData {
    Canceled,
    Warning,
}

impl SalaryDuplicateData {
    fn new(duplicate: &SalaryDuplicate) -> Self {
        Self {
            reference_month: duplicate.reference_month.format("%Y-%m").to_string(),
            outcome: match duplicate.outcome {
                SalaryDuplicateOutcome::Canceled => SalaryDuplicateOutcomeData::Canceled,
                SalaryDuplicateOutcome::Warning => SalaryDuplicateOutcomeData::Warning,
            },
            canceled_payment_ids: duplicate.canceled_payment_ids.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RegisteredEmployeePaymentBody {
    data: EmployeePaymentData,
    #[schema(required = true)]
    salary_duplicate: Option<SalaryDuplicateData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeePaymentTotals {
    amount: i64,
    /// What the filtered advances that go on to other months still have for the next salaries
    #[schema(required = false)]
    waiting_advances: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeePaymentListMeta {
    page: u32,
    per_page: u32,
    total: i64,
    totals: EmployeePaymentTotals,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeePaymentListBody {
    data: Vec<EmployeePaymentData>,
    meta: EmployeePaymentListMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EmployeePaymentListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    employee_id: Option<Uuid>,
    #[param(example = "salary")]
    kind: Option<String>,
    #[param(example = "registered")]
    status: Option<String>,
    #[param(example = "2026-09")]
    from_month: Option<String>,
    #[param(example = "2026-10")]
    to_month: Option<String>,
    #[param(value_type = Option<String>, example = "scheduled_salary")]
    origin: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EmployeePaymentSummaryQuery {
    #[param(value_type = String, example = "2026-09")]
    from_month: Option<String>,
    #[param(value_type = String, example = "2026-10")]
    to_month: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeeMonthData {
    employee_id: Uuid,
    #[schema(required = true, example = "José Pereira")]
    employee_name: Option<String>,
    #[schema(example = "2026-09")]
    month: String,
    total: i64,
    #[schema(example = json!({"salary": 250_000, "advance": 50_000}))]
    by_kind: BTreeMap<String, i64>,
    #[schema(example = 4.5)]
    days: f64,
}

impl From<EmployeeMonth> for EmployeeMonthData {
    fn from(line: EmployeeMonth) -> Self {
        Self {
            employee_id: line.employee_id,
            employee_name: line.employee_name,
            month: line.month.format("%Y-%m").to_string(),
            total: line.total,
            by_kind: line
                .by_kind
                .into_iter()
                .map(|(kind, amount)| (kind.as_str().to_string(), amount))
                .collect(),
            days: days_number(line.days).unwrap_or_default(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeePaymentSummaryBody {
    data: Vec<EmployeeMonthData>,
}

/// A closed month names the typed date it refused. An account answers for the payment's day even in
/// the month of reference; the month of another bill the payment changes names none.
fn register_error(
    error: UseCaseError,
    reference_month: Option<NaiveDate>,
    settled_on: Option<NaiveDate>,
    due_on: Option<NaiveDate>,
) -> Response {
    let UseCaseError::PeriodClosed {
        message,
        scope,
        month,
        account_id,
    } = error
    else {
        return error.into_response();
    };
    let field = if scope == PeriodScope::Account {
        Some("paid_from.settled_on")
    } else {
        [
            ("reference_month", reference_month),
            ("paid_from.settled_on", settled_on),
            ("due_on", due_on),
        ]
        .into_iter()
        .find(|(_, typed)| typed.map(first_of_month) == Some(month))
        .map(|(field, _)| field)
    };
    let mut body = ErrorBody::new("period_closed", &message);
    body.error.field = field.map(str::to_string);
    body.error.scope = Some(scope);
    body.error.month = Some(month.format("%Y-%m").to_string());
    body.error.account_id = account_id;
    (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response()
}

#[utoipa::path(
    post,
    path = "/employee-payments",
    operation_id = "finance_employee_payment_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per payment, sent again with every retry of the same request. For 7 days, the same key and body answer the payment the first request saved, and save nothing")),
    request_body(
        content = RegisterEmployeePaymentBody,
        description = "A payment to an employee (a partner of type `employee`): its `kind` (`salary`, `daily_wage`, `advance`, `overtime`, `vacation`, `thirteenth_salary`, `termination`, `bonus`, or `other`), the `reference_month` it pays (`yyyy-mm`), the `amount` paid, the `days` it pays (only and always for `daily_wage`, in halves: `4.5`), an expense `category_id`, and either the payable's `due_on` or `paid_from`, for one already paid (the payable is then settled on that date from that account)"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the payment the first request saved, as it is now; nothing is saved and no automatic launch is canceled. `salary_duplicate` is `null`, or `outcome: warning` while an automatic launch of that employee and month still stands. For a caller without `employee_payment:read`, `salary_duplicate` and the payable's fields are always `null`", body = RegisteredEmployeePaymentBody),
        (status = 201, description = "The payment and its payable to the employee, described `{tipo} {mm/aaaa}` (`Salário 09/2026`, `Diárias 09/2026 (4,5 dias)`). For a `salary`, the automatic launches of that employee and month with no settlement at all are canceled in the same operation (the clerk as actor) and listed in `salary_duplicate` (`outcome: canceled`); when every one has a settlement nothing changes (`outcome: warning`); `salary_duplicate` is `null` when there is no automatic launch of that month, and for every other kind", body = RegisteredEmployeePaymentBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The card, or: The employee, the category, or the account doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "`card_id` debits another account than `account_id`, or has another account of its own (`card_account_changed`); The category or the account was removed at the same time, or the month's payments kept changing during the registration (`conflict`); the month's advances or salaries changed since `month_seen` (`salary_month_changed`)", body = ErrorBody),
        (status = 422, description = "A closed month (`period_closed`, with `scope`, `month`, and as `field` the typed date it refused: `reference_month`, `due_on`, or `paid_from.settled_on`, always for a closed account or a card's bill already checked; none when it is the due date of the automatic salary this payment changes). The date before a credit card started (`card_before_start`), its account sent without `card_id` (`card_has_bills`); A partner without the type `employee` (`partner_not_employee`), an income category (`category_kind_mismatch`), a `salary` that cancels a bigger automatic one, or any for a caller without `employee_payment:read`, without `confirm_smaller_salary` (`salary_smaller_than_automatic`), one more `salary` of a month whose automatic one has any payment, without it too (`salary_month_already_paid`), or invalid data (`invalid`, with `field`: `amount`, `kind`, `reference_month`, `days`, `due_on` when both or neither of `due_on` and `paid_from` come, `notes`, `paid_from.settled_on`); the `Idempotency-Key` already saved a payment with another body (`idempotency_key_reused`), or that payment was canceled since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    month_key: Option<Extension<MonthKeyHandle>>,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterEmployeePaymentBody>,
) -> Response {
    let reference_month = body
        .reference_month
        .as_deref()
        .and_then(|month| parse_month("reference_month", month).ok());
    let settled_on = body.paid_from.map(|paid| paid.settled_on);
    let registered =
        RegisterEmployeePaymentUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .confirming_smaller_salary(body.confirm_smaller_salary)
            .seeing_month(
                body.month_seen,
                month_key.map(|Extension(MonthKeyHandle(key))| key),
            )
            .handle(
                &actor,
                RegisterEmployeePaymentRequest {
                    retry,
                    employee_id: body.employee_id,
                    kind: body.kind,
                    reference_month: body.reference_month,
                    amount: body.amount,
                    days: body.days,
                    category_id: body.category_id,
                    notes: body.notes,
                    due_on: body.due_on,
                    paid_from: body.paid_from.map(Into::into),
                },
            )
            .await;
    let response = match registered {
        Ok(response) => response,
        Err(error) => return register_error(error, reference_month, settled_on, body.due_on),
    };
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let mut data = EmployeePaymentData::new(&response.data, &response.labels, 0);
    if !actor.has("employee_payment:read") {
        data.deducted_amount = None;
    }
    (
        status,
        Json(RegisteredEmployeePaymentBody {
            data,
            salary_duplicate: response
                .salary_duplicate
                .as_ref()
                .map(SalaryDuplicateData::new),
        }),
    )
        .into_response()
}

#[utoipa::path(
    get,
    path = "/employee-payments",
    operation_id = "finance_employee_payment_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(EmployeePaymentListQuery),
    responses(
        (status = 200, description = "The company's payments to employees, latest month first (`reference_month`, `created_at`, then `id`); `from_month` and `to_month` (`yyyy-mm`) bound the month of reference; `origin` (`manual` or `scheduled_salary`) filters who created the payment, and every item carries its `origin`; each one carries its payable (`title_id`, `title_status`, `open_amount`, `title_next_due_on`, `title_overdue`, all `null` once canceled); `meta.totals.amount` sums the filtered payments not canceled, and `meta.totals.waiting_advances` what the filtered advances still have for the next salaries, on every page", body = EmployeePaymentListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, kind, status, origin, or months (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<EmployeePaymentListQuery>,
) -> Result<Json<EmployeePaymentListBody>, UseCaseError> {
    let response =
        ListEmployeePaymentsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListEmployeePaymentsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    employee_id: query.employee_id,
                    kind: query.kind,
                    status: query.status,
                    from_month: query.from_month,
                    to_month: query.to_month,
                    origin: query.origin,
                },
            )
            .await?;
    let meta: PageMeta = response.meta;
    Ok(Json(EmployeePaymentListBody {
        data: response
            .data
            .iter()
            .map(|payment| {
                let undeducted = response.undeducted_advances.get(&payment.id());
                EmployeePaymentData::new(
                    payment,
                    &response.labels,
                    undeducted.copied().unwrap_or_default(),
                )
                .with_carries(payment, &response.carries)
            })
            .collect(),
        meta: EmployeePaymentListMeta {
            page: meta.page,
            per_page: meta.per_page,
            total: meta.total,
            totals: EmployeePaymentTotals {
                amount: response.amount,
                waiting_advances: response.waiting_advances,
            },
        },
    }))
}

#[utoipa::path(
    get,
    path = "/employee-payments/summary",
    operation_id = "finance_employee_payment_summary",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(EmployeePaymentSummaryQuery),
    responses(
        (status = 200, description = "For the months from `from_month` to `to_month` (`yyyy-mm`, both required), each employee and month with payments not canceled: the `total`, the total per kind (`by_kind`), and the `days` of the month's daily wages (`0` when none), ordered by month, then name", body = EmployeePaymentSummaryBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A missing or invalid month (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn summary(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<EmployeePaymentSummaryQuery>,
) -> Result<Json<EmployeePaymentSummaryBody>, UseCaseError> {
    let response =
        EmployeePaymentSummaryUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                EmployeePaymentSummaryRequest {
                    from_month: query.from_month,
                    to_month: query.to_month,
                },
            )
            .await?;
    Ok(Json(EmployeePaymentSummaryBody {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdvanceSplitQuery {
    employee_id: Uuid,
    #[param(value_type = String, example = "2026-12")]
    reference_month: Option<String>,
    #[param(example = 380_000)]
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceSplitPartData {
    #[schema(example = "2026-12")]
    month: String,
    #[schema(example = 299_999)]
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceSplitData {
    /// What each automatic salary launched already would take, by month; one with a payment, or of
    /// a closed month, takes nothing
    deductions: Vec<AdvanceSplitPartData>,
    /// What would wait for the next automatic salaries
    #[schema(example = 80_001)]
    waiting_amount: i64,
    /// Why the salary of the advance's own month takes nothing; `null` when it takes a part.
    /// `salary_paid`: it has a payment; `month_closed`: its month, or the one it is due in, is
    /// closed; `salary_not_launched`: the automatic one isn't there, and no later one takes it now
    /// (`null` when one does); `first_salary_not_launched`: the employee has none yet, and the first
    /// one will be of this month; `salary_used_up`: other advances and discounts took all it could
    /// give
    #[schema(required = true)]
    no_deduction_reason: Option<NoDeductionReasonData>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoDeductionReasonData {
    SalaryPaid,
    MonthClosed,
    SalaryNotLaunched,
    FirstSalaryNotLaunched,
    SalaryUsedUp,
}

impl From<NoDeduction> for NoDeductionReasonData {
    fn from(reason: NoDeduction) -> Self {
        match reason {
            NoDeduction::SalaryPaid => Self::SalaryPaid,
            NoDeduction::MonthClosed => Self::MonthClosed,
            NoDeduction::SalaryNotLaunched => Self::SalaryNotLaunched,
            NoDeduction::FirstSalaryNotLaunched => Self::FirstSalaryNotLaunched,
            NoDeduction::SalaryUsedUp => Self::SalaryUsedUp,
        }
    }
}

impl From<AdvanceSplit> for AdvanceSplitData {
    fn from(split: AdvanceSplit) -> Self {
        Self {
            deductions: split
                .deductions
                .into_iter()
                .map(|(month, amount)| AdvanceSplitPartData {
                    month: month.format("%Y-%m").to_string(),
                    amount,
                })
                .collect(),
            waiting_amount: split.waiting_amount,
            no_deduction_reason: split.no_deduction.map(Into::into),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceSplitBody {
    #[schema(required = true)]
    data: Option<AdvanceSplitData>,
}

#[utoipa::path(
    get,
    path = "/employee-payments/advance-split",
    operation_id = "finance_employee_payment_advance_split",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(AdvanceSplitQuery),
    responses(
        (status = 200, description = "What an `advance` of this employee, `reference_month` (`yyyy-mm`) and `amount` would take off each automatic salary if it were recorded now; nothing is saved. `data` is `null` when an advance of that month does not go on to another one: it only comes off the salary of its own month, or the employee has no automatic salary", body = AdvanceSplitBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:create` or `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A missing or invalid month, or an invalid amount (`invalid`, with `field`); or the automatic salaries leave no room to count it (`salary_deductions_exceed`), as recording it would answer", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn advance_split(
    State(finance): FinanceState,
    launches: Option<Extension<SalaryLaunchHandle>>,
    actor: Actor,
    ApiQuery(query): ApiQuery<AdvanceSplitQuery>,
) -> Result<Json<AdvanceSplitBody>, UseCaseError> {
    let launches = launches.map(|Extension(SalaryLaunchHandle(launches))| launches);
    let response = AdvanceSplitUseCase::new(finance.repositories.clone(), launches)
        .handle(
            &actor,
            AdvanceSplitRequest {
                employee_id: query.employee_id,
                reference_month: query.reference_month,
                amount: query.amount,
            },
        )
        .await?;
    Ok(Json(AdvanceSplitBody {
        data: response.data.map(Into::into),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MonthSalaryQuery {
    employee_id: Uuid,
    #[param(value_type = String, example = "2027-01")]
    reference_month: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthSalaryData {
    /// The automatic salary of the month is still to come. `false` for a month launched already (even if
    /// canceled since), typed by hand, closed or stopped, and for who has no automatic salary in it
    will_launch: bool,
    /// The month has an `advance` of this employee
    has_advances: bool,
    /// What that salary would leave to pay, after its lines and advances; `null` when none is to come,
    /// and without `employee_payment:read`
    #[schema(required = true, example = 230_000)]
    left_amount: Option<i64>,
    /// The sum of the month's advances; `null` without `employee_payment:read`
    #[schema(required = true, example = 50_000)]
    advances_amount: Option<i64>,
    /// Opaque: sent back in `POST /employee-payments`, which refuses the `salary` when the month changed
    /// since. It holds no amount
    #[serde(skip_serializing_if = "Option::is_none")]
    month_seen: Option<String>,
}

impl From<MonthSalary> for MonthSalaryData {
    fn from(salary: MonthSalary) -> Self {
        Self {
            will_launch: salary.will_launch,
            has_advances: salary.has_advances,
            left_amount: salary.left_amount,
            advances_amount: salary.advances_amount,
            month_seen: salary.month_seen,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthSalaryBody {
    data: MonthSalaryData,
}

#[utoipa::path(
    get,
    path = "/employee-payments/month-salary",
    operation_id = "finance_employee_payment_month_salary",
    tag = "finance",
    security(("session" = [])),
    params(MonthSalaryQuery),
    responses(
        (status = 200, description = "Whether the automatic salary of `reference_month` (`yyyy-mm`) of this employee is still to be launched, and what it would leave to pay as counted by the launch itself; nothing is saved. For the form of a `salary` typed by hand", body = MonthSalaryBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:create`, an integration key or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A missing or invalid month (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn month_salary(
    State(finance): FinanceState,
    launches: Option<Extension<SalaryLaunchHandle>>,
    month_key: Option<Extension<MonthKeyHandle>>,
    actor: Actor,
    ApiQuery(query): ApiQuery<MonthSalaryQuery>,
) -> Result<Json<MonthSalaryBody>, UseCaseError> {
    let launches = launches.map(|Extension(SalaryLaunchHandle(launches))| launches);
    let salary = MonthSalaryUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
        launches,
    )
    .sealing(month_key.map(|Extension(MonthKeyHandle(key))| key))
    .handle(
        &actor,
        MonthSalaryRequest {
            employee_id: query.employee_id,
            reference_month: query.reference_month,
        },
    )
    .await?;
    Ok(Json(MonthSalaryBody {
        data: salary.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/employee-payments/{id}",
    operation_id = "finance_employee_payment_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The payment's id")),
    responses(
        (status = 200, description = "The payment, with its payable", body = EmployeePaymentBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such payment in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<EmployeePaymentBody>, UseCaseError> {
    let response =
        GetEmployeePaymentUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetEmployeePaymentRequest { id })
            .await?;
    Ok(Json(EmployeePaymentBody {
        data: EmployeePaymentData::new(
            &response.data,
            &response.labels,
            response
                .undeducted_advances
                .get(&id)
                .copied()
                .unwrap_or_default(),
        )
        .with_carries(&response.data, &response.carries),
    }))
}

#[utoipa::path(
    post,
    path = "/employee-payments/{id}/cancel",
    operation_id = "finance_employee_payment_cancel",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The payment's id")),
    responses(
        (status = 200, description = "The payment, canceled, and its payable removed; names and the payable's fields null", body = EmployeePaymentBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such payment in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Already canceled (`invalid`, with `field` `status`); its `reference_month`, or the due date of its payable not paid, is in a closed month (`period_closed`, with `scope` and `month`), told before the payable's settlement (`title_has_settlements`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<EmployeePaymentBody>, UseCaseError> {
    let response = CancelEmployeePaymentUseCase::new(finance.repositories.clone())
        .handle(&actor, CancelEmployeePaymentRequest { id })
        .await?;
    Ok(Json(EmployeePaymentBody {
        data: EmployeePaymentData::new(&response.data, &response.labels, 0),
    }))
}

#[utoipa::path(
    post,
    path = "/employee-payments/{id}/deduct-advances",
    operation_id = "finance_employee_payment_deduct_advances",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The automatic salary's payment id")),
    responses(
        (status = 200, description = "The automatic salary with the month's advances still not deducted taken off it, and its payable with what is left to pay, at least one cent", body = EmployeePaymentBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:create` or `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such payment in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not an automatic salary, or canceled (`not_scheduled_salary`), its payable has a settlement (`title_has_settlements`), the month has no advance to deduct (`no_advance_to_deduct`), it leaves no room for an advance taken already (`salary_deductions_exceed`), or its month or the one its payable is due in is closed (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn deduct_advances(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<EmployeePaymentBody>, UseCaseError> {
    let response = DeductAdvancesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, DeductAdvancesRequest { id })
        .await?;
    Ok(Json(EmployeePaymentBody {
        data: EmployeePaymentData::new(&response.data, &response.labels, 0)
            .with_carries(&response.data, &response.carries),
    }))
}

#[utoipa::path(
    put,
    path = "/employee-payments/{id}/salary-lines",
    operation_id = "finance_employee_payment_set_salary_lines",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The automatic salary's payment id")),
    request_body = SetSalaryLinesBody,
    responses(
        (status = 200, description = "The automatic salary with its lines, and its payable with what is left to pay", body = EmployeePaymentBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee_payment:create` or `employee_payment:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such payment in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The payment changed since `version` was read, and nothing was saved (`conflict`)", body = ErrorBody),
        (status = 422, description = "Not an automatic salary, or canceled (`not_scheduled_salary`), its payable has a settlement (`title_has_settlements`), the deductions leave less than one cent to pay (`salary_deductions_exceed`), its month or the one its payable is due in is closed (`period_closed`), or invalid data (`invalid`, with `field`: `name`, `kind`, `amount`, `notes`, `lines`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_salary_lines(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<SetSalaryLinesBody>,
) -> Result<Json<EmployeePaymentBody>, UseCaseError> {
    let response = SetSalaryLinesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            SetSalaryLinesRequest {
                id,
                version: body.version,
                lines: body
                    .lines
                    .into_iter()
                    .map(|line| SalaryLineRequest {
                        name: line.name,
                        kind: line.kind,
                        amount: line.amount,
                        notes: line.notes,
                    })
                    .collect(),
            },
        )
        .await?;
    let undeducted = response
        .undeducted_advances
        .get(&response.data.id())
        .copied()
        .unwrap_or_default();
    Ok(Json(EmployeePaymentBody {
        data: EmployeePaymentData::new(&response.data, &response.labels, undeducted)
            .with_carries(&response.data, &response.carries),
    }))
}
