use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::error::StaffError;
use super::salary::{LaunchedMonthData, PaidAtOldAmountData, SalaryDueRuleData};
use super::{StaffState, present};
use crate::application::usecases::employee::EmployeeLabels;
use crate::application::usecases::employee::change_kind::ChangeEmployeeKindRequest;
use crate::application::usecases::employee::get::GetEmployeeRequest;
use crate::application::usecases::employee::get_own::GetOwnEmployeeRequest;
use crate::application::usecases::employee::list::ListEmployeesRequest;
use crate::application::usecases::employee::purge::PurgeEmployeeRequest;
use crate::application::usecases::employee::register::RegisterEmployeeRequest;
use crate::application::usecases::employee::remove::RemoveEmployeeRequest;
use crate::application::usecases::employee::terminate::TerminateEmployeeRequest;
use crate::application::usecases::employee::update::UpdateEmployeeRequest;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_raise::PaidAtOldAmount;
use crate::enterprise::value_objects::employment_kind::{EmploymentKind, EmploymentStatus};
use crate::enterprise::value_objects::month::Month;

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EmploymentKindData {
    Registered,
    DayLaborer,
    /// "PJ".
    Contractor,
}

impl From<EmploymentKind> for EmploymentKindData {
    fn from(kind: EmploymentKind) -> Self {
        match kind {
            EmploymentKind::Registered => Self::Registered,
            EmploymentKind::DayLaborer => Self::DayLaborer,
            EmploymentKind::Contractor => Self::Contractor,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EmploymentStatusData {
    Active,
    Terminated,
}

impl From<EmploymentStatus> for EmploymentStatusData {
    fn from(status: EmploymentStatus) -> Self {
        match status {
            EmploymentStatus::Active => Self::Active,
            EmploymentStatus::Terminated => Self::Terminated,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterEmployeeBody {
    partner_id: Uuid,
    #[schema(value_type = Option<EmploymentKindData>, example = "registered")]
    kind: Option<String>,
    user_id: Option<Uuid>,
    #[schema(example = "Operador de secador")]
    job_title: Option<String>,
    #[schema(example = "2024-03-01")]
    admitted_on: Option<NaiveDate>,
    notes: Option<String>,
    /// Monthly salary in cents: required for `registered` and `contractor`, refused for
    /// `day_laborer`; more than zero, at most R$ 100 bi.
    #[schema(example = 250_000)]
    salary: Option<i64>,
    /// `contractor` only: the day of the month the salary is due, 1 to 28.
    #[schema(minimum = 1, maximum = 28, example = 10)]
    pay_day: Option<i64>,
    /// An expense category of finance; required with `salary`.
    salary_category_id: Option<Uuid>,
    /// Whether the previous month's salary, already past its due date, was paid: `true`
    /// launches nothing for it. Required when `salary-preview` answers a `previous_month`
    /// (422 `previous_month_unanswered`), ignored otherwise.
    previous_month_paid: Option<bool>,
    /// Whether he appears on the day view even without a punch; absent or `null` follows his
    /// kind (only `registered` appears).
    expected_to_punch: Option<bool>,
    /// His sector: a cost center of payroll, where his cost goes from the next month recorded.
    cost_center_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateEmployeeBody {
    job_title: Option<String>,
    admitted_on: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    user_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>)]
    terminated_on: Option<Option<NaiveDate>>,
    /// Cents; `null` answers 422 (`salary-launches/stop` stops the launches).
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    salary: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>, minimum = 1, maximum = 28)]
    pay_day: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    salary_category_id: Option<Option<Uuid>>,
    /// First day of the reference month a new `salary` amount applies from. Only read when
    /// `salary` changes on an employee whose terms already exist; absent or `null` is the
    /// current month. Any past month, at most the next one (422 `invalid` otherwise). The
    /// launched payables from that month on, not yet settled, take the new amount.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>, example = "2026-11-01")]
    salary_starts_reference_month: Option<Option<NaiveDate>>,
    /// As in the register, when the salary is set for the first time or `admitted_on` moves
    /// back over months already past due.
    previous_month_paid: Option<bool>,
    /// As in the register; `null` follows his kind again.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<bool>)]
    expected_to_punch: Option<Option<bool>>,
    /// As in the register; `null` leaves him without a sector.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    cost_center_id: Option<Option<Uuid>>,
    version: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TerminateEmployeeBody {
    #[schema(example = "2026-09-30")]
    terminated_on: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChangeEmployeeKindBody {
    #[schema(value_type = Option<EmploymentKindData>, example = "registered")]
    kind: Option<String>,
    /// The first day in the new kind; the current record ends the day before.
    #[schema(example = "2026-12-01")]
    starts_on: Option<NaiveDate>,
    /// As in the register, for the new kind.
    #[schema(example = 250_000)]
    salary: Option<i64>,
    #[schema(minimum = 1, maximum = 28, example = 10)]
    pay_day: Option<i64>,
    salary_category_id: Option<Uuid>,
    /// As in the register.
    previous_month_paid: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeeData {
    id: Uuid,
    partner_id: Uuid,
    #[schema(required = true, example = "José da Silva")]
    partner_name: Option<String>,
    #[schema(required = true)]
    partner_document: Option<String>,
    kind: EmploymentKindData,
    #[schema(example = "Operador de secador")]
    job_title: String,
    admitted_on: NaiveDate,
    #[schema(required = true)]
    terminated_on: Option<NaiveDate>,
    status: EmploymentStatusData,
    #[schema(required = true)]
    user_id: Option<Uuid>,
    #[schema(required = true, example = "14999999999")]
    user_phone: Option<String>,
    #[schema(required = true)]
    user_is_member: Option<bool>,
    /// Whether the linked account is an owner of the company now; `null` without `user_id`.
    #[schema(required = true)]
    user_is_owner: Option<bool>,
    /// The Brasília day the linked account's current membership began; `null` when it is not
    /// a member. A termination ends the access only when this day is not after `terminated_on`.
    #[schema(required = true, example = "2026-03-02")]
    user_member_since: Option<NaiveDate>,
    /// Whether a terminated employee's account is linked to another record of the company, not
    /// removed and not ended, that keeps the access.
    /// `false` without `terminated_on`; `null` without `user_id`.
    #[schema(required = true)]
    user_rehired: Option<bool>,
    #[schema(required = true)]
    notes: Option<String>,
    /// The choice of showing him on the day view even without a punch; `null` follows his
    /// kind (only `registered` appears).
    #[schema(required = true)]
    expected_to_punch: Option<bool>,
    /// His sector, a cost center of payroll; `null` without one.
    #[schema(required = true)]
    cost_center_id: Option<Uuid>,
    /// Cents; `null` when not set or the caller lacks `employee_payment:read`.
    #[schema(required = true, example = 250_000)]
    salary: Option<i64>,
    #[schema(required = true, example = 10)]
    pay_day: Option<u8>,
    #[schema(required = true)]
    salary_due_rule: Option<SalaryDueRuleData>,
    #[schema(required = true)]
    salary_category_id: Option<Uuid>,
    #[schema(required = true, example = "Salários")]
    salary_category_name: Option<String>,
    /// `yyyy-mm`: the first month the schedule may launch.
    #[schema(required = true, example = "2026-11")]
    salary_starts_month: Option<String>,
    /// `yyyy-mm`: the reference month informed as already paid when the salary was first set;
    /// nothing was launched for it.
    #[schema(required = true, example = "2026-10")]
    salary_informed_paid_month: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    /// In the answers of `register` and `update`: the months this change requested
    /// (`null` without `employee_payment:read`).
    #[serde(skip_serializing_if = "Option::is_none")]
    launched_months: Option<Vec<LaunchedMonthData>>,
    /// In the answer of `terminate`: the months (`yyyy-mm`, due month) whose withdrawal
    /// started (`null` without `employee_payment:read`).
    #[serde(skip_serializing_if = "Option::is_none")]
    canceled_months: Option<Vec<String>>,
    /// In the answer of `update`, when the amount changed: the reference months (`yyyy-mm`)
    /// of the launched payables whose new amount was asked of finance (`null` without
    /// `employee_payment:read`).
    #[serde(skip_serializing_if = "Option::is_none")]
    amount_changed_months: Option<Vec<String>>,
    /// In the answer of `update`, when the amount grew: the months already paid for less
    /// than the new amount, and what is missing (AC-47); shown once, never stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    paid_at_old_amount: Option<PaidAtOldAmountData>,
}

impl EmployeeData {
    fn new(employee: &Employee, labels: &EmployeeLabels) -> Self {
        Self {
            id: employee.id(),
            partner_id: employee.partner_id(),
            partner_name: labels
                .partner_name(employee.partner_id())
                .map(str::to_string),
            partner_document: labels
                .partner_document(employee.partner_id())
                .map(str::to_string),
            kind: employee.kind().into(),
            job_title: employee.job_title().to_string(),
            admitted_on: employee.admitted_on(),
            terminated_on: employee.terminated_on(),
            status: employee.status(labels.today()).into(),
            user_id: employee.user_id(),
            user_phone: employee
                .user_id()
                .and_then(|user_id| labels.user_phone(user_id))
                .map(str::to_string),
            user_is_member: employee
                .user_id()
                .map(|user_id| labels.user_is_member(user_id)),
            user_is_owner: employee
                .user_id()
                .map(|user_id| labels.user_is_owner(user_id)),
            user_member_since: employee
                .user_id()
                .and_then(|user_id| labels.user_member_since(user_id)),
            user_rehired: employee
                .user_id()
                .map(|_| labels.user_rehired(employee.id())),
            notes: employee.notes().map(str::to_string),
            expected_to_punch: employee.expected_to_punch(),
            cost_center_id: employee.cost_center_id(),
            salary: None,
            pay_day: None,
            salary_due_rule: None,
            salary_category_id: None,
            salary_category_name: None,
            salary_starts_month: None,
            salary_informed_paid_month: None,
            version: employee.version(),
            created_at: employee.created_at(),
            deleted_at: employee.deleted_at(),
            launched_months: None,
            canceled_months: None,
            amount_changed_months: None,
            paid_at_old_amount: None,
        }
        .with_salary(employee, labels)
    }

    fn with_salary(mut self, employee: &Employee, labels: &EmployeeLabels) -> Self {
        let Some(terms) = employee.salary().filter(|_| labels.salary_visible()) else {
            return self;
        };
        self.salary = Some(terms.amount());
        self.pay_day = terms.pay_day();
        self.salary_due_rule = Some(terms.due_rule().into());
        self.salary_category_id = Some(terms.category_id());
        self.salary_category_name = labels
            .category_name(terms.category_id())
            .map(str::to_string);
        self.salary_starts_month = Some(terms.starts_month().label());
        self.salary_informed_paid_month = terms.informed_paid_month().map(|month| month.label());
        self
    }

    fn launched(mut self, launched: &[SalaryLaunch], labels: &EmployeeLabels) -> Self {
        self.launched_months = labels
            .salary_visible()
            .then(|| launched.iter().map(LaunchedMonthData::new).collect());
        self
    }

    fn raised(
        mut self,
        changed: Option<&[Month]>,
        paid: Option<&PaidAtOldAmount>,
        labels: &EmployeeLabels,
    ) -> Self {
        if !labels.salary_visible() {
            return self;
        }
        self.amount_changed_months =
            changed.map(|months| months.iter().map(|month| month.label()).collect());
        self.paid_at_old_amount = paid.map(PaidAtOldAmountData::from);
        self
    }

    fn canceled(mut self, months: &[Month], labels: &EmployeeLabels) -> Self {
        self.canceled_months = labels
            .salary_visible()
            .then(|| months.iter().map(|month| month.label()).collect());
        self
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeeBody {
    data: EmployeeData,
}

impl EmployeeBody {
    fn new(employee: &Employee, labels: &EmployeeLabels) -> Self {
        Self {
            data: EmployeeData::new(employee, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeeListBody {
    data: Vec<EmployeeData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EmployeeListQuery {
    #[param(example = "active")]
    status: Option<String>,
    #[param(value_type = Option<EmploymentKindData>)]
    kind: Option<String>,
    partner_id: Option<Uuid>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/employees",
    operation_id = "staff_employee_register",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterEmployeeBody,
    responses(
        (status = 201, description = "The employee, `active`, with `launched_months` (normally the current and the next month, `pending`); `partner_document` and `user_phone` are `null` unless the caller has `employee:read`, the salary fields unless `employee_payment:read`", body = EmployeeBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:create`, `time_punch:update` with a `user_id`, or `employee_payment:read` and `employee_payment:create` for a `registered` or `contractor` (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such partner or cost center in the company, or removed, or a `user_id` that is no account (`not_found`)", body = ErrorBody),
        (status = 409, description = "The person is already an active employee (`employee_exists`), the account is linked to another employee (`employee_account_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The partner isn't marked Funcionário (`partner_not_employee`), the account isn't a member (`not_a_member`), an income category (`category_kind_mismatch`), a past-due month to ask about with no `previous_month_paid` (`previous_month_unanswered`), or invalid data (`invalid`, with `field`: `kind`, `job_title`, `admitted_on`, `notes`, `terminated_on`, `salary`, `pay_day`, `salary_category_id`; the records of one person never overlap)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): StaffState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterEmployeeBody>,
) -> Result<(StatusCode, Json<EmployeeBody>), StaffError> {
    let response = usecases
        .register_employee
        .handle(
            &actor,
            RegisterEmployeeRequest {
                partner_id: body.partner_id,
                kind: body.kind,
                user_id: body.user_id,
                job_title: body.job_title,
                admitted_on: body.admitted_on,
                notes: body.notes,
                salary: body.salary,
                pay_day: body.pay_day,
                salary_category_id: body.salary_category_id,
                previous_month_paid: body.previous_month_paid,
                expected_to_punch: body.expected_to_punch,
                cost_center_id: body.cost_center_id,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(EmployeeBody {
            data: EmployeeData::new(&response.data, &response.labels)
                .launched(&response.launched, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/employees",
    operation_id = "staff_employee_list",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(EmployeeListQuery),
    responses(
        (status = 200, description = "The company's employees not removed, by `admitted_on` (newest first), then `id`; `status` is `active` (the default), `terminated`, or `all`", body = EmployeeListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, `status`, or `kind` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): StaffState,
    actor: Actor,
    ApiQuery(query): ApiQuery<EmployeeListQuery>,
) -> Result<Json<EmployeeListBody>, StaffError> {
    let response = usecases
        .list_employees
        .handle(
            &actor,
            ListEmployeesRequest {
                status: query.status,
                kind: query.kind,
                partner_id: query.partner_id,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(EmployeeListBody {
        data: response
            .data
            .iter()
            .map(|employee| EmployeeData::new(employee, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/employees/me",
    operation_id = "staff_employee_get_own",
    tag = "staff",
    security(("session" = [])),
    responses(
        (status = 200, description = "The current employee linked to the logged-in account in the active company; no permission needed", body = EmployeeBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 404, description = "The account isn't linked to a current employee of the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "The account is linked to an employee whose admission is still to come (`not_admitted_yet`); the message carries his own admission date", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get_own(
    State(usecases): StaffState,
    actor: Actor,
) -> Result<Json<EmployeeBody>, UseCaseError> {
    let response = usecases
        .get_own_employee
        .handle(&actor, GetOwnEmployeeRequest)
        .await?;
    Ok(Json(EmployeeBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    get,
    path = "/employees/{id}",
    operation_id = "staff_employee_get",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    responses(
        (status = 200, description = "The employee", body = EmployeeBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed; also to an employee without `employee:read` (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<EmployeeBody>, StaffError> {
    let response = usecases
        .get_employee
        .handle(&actor, GetEmployeeRequest { id })
        .await?;
    Ok(Json(EmployeeBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    patch,
    path = "/employees/{id}",
    operation_id = "staff_employee_update",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body(
        content = UpdateEmployeeBody,
        description = "Only the fields that change: `job_title`, `admitted_on`, `notes`, `user_id` (`null` unlinks), `terminated_on` (`null` undoes a termination), `salary`, `salary_starts_reference_month` (with a new amount), `pay_day`, `salary_category_id` (a first salary needs the whole group), `previous_month_paid` (with a first salary or an earlier `admitted_on`), `expected_to_punch` (`null` follows the kind), `cost_center_id` (`null` leaves no sector), and the `version` read; any other field, `kind` included, answers 400"
    ),
    responses(
        (status = 200, description = "The employee with the changes and `launched_months` (the months this change requested), `amount_changed_months` and `paid_at_old_amount` when the amount changed; `partner_document` and `user_phone` are `null` unless the caller has `employee:read`, the salary fields unless `employee_payment:read`", body = EmployeeBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:update`, `time_punch:update` when `user_id` links, changes, or unlinks the account, or `employee_payment:read` and `employee_payment:create` with a salary field (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such employee or cost center in the company, or removed, or a `user_id` that is no account (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another active employee of the person (`employee_exists`), the account linked to another employee (`employee_account_in_use`), another `version` (`conflict`), or a month in range still being launched when the amount or the admission changes (`salary_launch_pending`, message \"Os meses ainda estão sendo lançados. Tente de novo em instantes.\")", body = ErrorBody),
        (status = 422, description = "The account isn't a member (`not_a_member`), dates that would change the sheet of a closed month (`month_closed`), an income category (`category_kind_mismatch`), a past-due month to ask about with no `previous_month_paid` (`previous_month_unanswered`), or invalid data (`invalid`, with `field`: `job_title`, `notes`, `admitted_on`, `terminated_on`, `salary`, `salary_starts_reference_month` (not the first day of a month, or later than next month, message \"A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.\"), `pay_day`, `salary_category_id`; the records of one person never overlap; a salary on a terminated employee or `salary: null` is invalid on `salary`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateEmployeeBody>,
) -> Result<Json<EmployeeBody>, StaffError> {
    let response = usecases
        .update_employee
        .handle(
            &actor,
            UpdateEmployeeRequest {
                id,
                job_title: body.job_title,
                admitted_on: body.admitted_on,
                notes: body.notes,
                user_id: body.user_id,
                terminated_on: body.terminated_on,
                salary: body.salary,
                pay_day: body.pay_day,
                salary_category_id: body.salary_category_id,
                salary_starts_reference_month: body.salary_starts_reference_month.flatten(),
                previous_month_paid: body.previous_month_paid,
                expected_to_punch: body.expected_to_punch,
                cost_center_id: body.cost_center_id,
                version: body.version,
            },
        )
        .await?;
    Ok(Json(EmployeeBody {
        data: EmployeeData::new(&response.data, &response.labels)
            .launched(&response.launched, &response.labels)
            .raised(
                response.amount_changed_months.as_deref(),
                response.paid_at_old_amount.as_ref(),
                &response.labels,
            ),
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/terminate",
    operation_id = "staff_employee_terminate",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body = TerminateEmployeeBody,
    responses(
        (status = 200, description = "The employee with `terminated_on` and `canceled_months` (the months after the one that pays the termination month, whose withdrawal started); his linked `user_id` stays, for the screen to offer removing the member; `partner_document` and `user_phone` are `null` unless the caller has `employee:read`", body = EmployeeBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:update`, or `employee_payment:read` and `employee_payment:create` to move an existing termination later on an employee with a salary (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The employee was changed at the same time (`conflict`), or a termination in the admission month while that month is still being launched (`salary_launch_pending`)", body = ErrorBody),
        (status = 422, description = "A date missing, before the admission, before the last valid punch, or on or after the admission of the person's next record (`invalid`, with `field` `terminated_on`), or one that would change the sheet of a closed month (`month_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn terminate(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<TerminateEmployeeBody>,
) -> Result<Json<EmployeeBody>, StaffError> {
    let response = usecases
        .terminate_employee
        .handle(
            &actor,
            TerminateEmployeeRequest {
                id,
                terminated_on: body.terminated_on,
            },
        )
        .await?;
    Ok(Json(EmployeeBody {
        data: EmployeeData::new(&response.data, &response.labels)
            .canceled(&response.withdrawn_months, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/change-kind",
    operation_id = "staff_employee_change_kind",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    request_body = ChangeEmployeeKindBody,
    responses(
        (status = 201, description = "The new record, of the new kind and with the same account, with `launched_months`, and `canceled_months` of the one that ended; `partner_document` and `user_phone` are `null` unless the caller has `employee:read`", body = EmployeeBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:update` or `employee:create`, or `employee_payment:read` and `employee_payment:create` for a new kind `registered` or `contractor` (`forbidden`; a missing `employee_payment:*` adds `reason: salary_permission`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The employee was changed at the same time (`conflict`), or a month is still being launched (`salary_launch_pending`)", body = ErrorBody),
        (status = 422, description = "The record already has a last day (`employee_already_ended`), a first day that would change the sheet of a closed month (`month_closed`), an income category (`category_kind_mismatch`), a past-due month to ask about with no `previous_month_paid` (`previous_month_unanswered`), or invalid data (`invalid`, with `field`: `kind`, also for the current one; `starts_on`, on or before the admission or the last punch, not the first day of the current or a later month when the employee has a salary, or with a paid salary from it on; `salary`, `pay_day`, `salary_category_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn change_kind(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ChangeEmployeeKindBody>,
) -> Result<(StatusCode, Json<EmployeeBody>), StaffError> {
    let response = usecases
        .change_employee_kind
        .handle(
            &actor,
            ChangeEmployeeKindRequest {
                id,
                kind: body.kind,
                starts_on: body.starts_on,
                salary: body.salary,
                pay_day: body.pay_day,
                salary_category_id: body.salary_category_id,
                previous_month_paid: body.previous_month_paid,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(EmployeeBody {
            data: EmployeeData::new(&response.data, &response.labels)
                .launched(&response.launched, &response.labels)
                .canceled(&response.withdrawn_months, &response.labels),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/employees/{id}",
    operation_id = "staff_employee_remove",
    tag = "staff",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    responses(
        (status = 200, description = "The employee, removed; every launched salary not paid is withdrawn; `partner_document` and `user_phone` are `null` unless the caller has `employee:read`", body = EmployeeBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `employee:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company, or removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The employee was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The employee has punches or a closed month (`employee_has_records`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<EmployeeBody>, StaffError> {
    let response = usecases
        .remove_employee
        .handle(&actor, RemoveEmployeeRequest { id })
        .await?;
    Ok(Json(EmployeeBody {
        data: EmployeeData::new(&response.data, &response.labels)
            .canceled(&response.withdrawn_months, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/employees/{id}/purge",
    operation_id = "staff_employee_purge",
    tag = "staff",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The employee's id")),
    responses(
        (status = 200, description = "The employee as he was before being deleted for good, removed or not", body = EmployeeBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such employee in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A punch or a salary launch arrived at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The employee has punches (`employee_has_records`), or salaries launched still pending, launched or being canceled: remove him first (`employee_has_salary_launches`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): StaffState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<EmployeeBody>, UseCaseError> {
    let response = usecases
        .purge_employee
        .handle(&actor, PurgeEmployeeRequest { id })
        .await?;
    Ok(Json(EmployeeBody::new(&response.data, &response.labels)))
}
