use axum::Json;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::contract_attachment::bad_request;
use super::reconciliation::{BalancesData, CanCloseData, ReopenedMonthsData, refused};
use super::statement::{StatementsState, month};
use crate::application::repositories::traits::month_close_repository::MonthMarkEntry;
use crate::application::usecases::period_close::month::{
    CloseMonthRequest, CloseMonthUseCase, ReopenMonthRequest, ReopenMonthUseCase,
};
use crate::application::usecases::period_close::months::{
    GetMonthRequest, GetMonthUseCase, HistoryEntry, ListMonthsRequest, ListMonthsUseCase,
    MonthAccountView, MonthDetail, MonthSummary,
};
use crate::application::usecases::period_close::reopened::{
    ListChangedUseCase, ListReopenedUseCase, ReopenedPeriod,
};

fn yyyy_mm(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MonthsQuery {
    /// The year, 2000 to 2100
    #[param(minimum = 2000, maximum = 2100, example = 2026)]
    year: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthSummaryData {
    #[schema(example = "2026-11")]
    month: String,
    /// `open`, `closed` or `reopened`
    #[schema(example = "open")]
    state: &'static str,
    changed_after_close: bool,
    required_accounts: usize,
    closed_accounts: usize,
}

impl MonthSummaryData {
    fn of(summary: &MonthSummary) -> Self {
        Self {
            month: yyyy_mm(summary.month),
            state: summary.state.as_str(),
            changed_after_close: summary.changed_after_close,
            required_accounts: summary.required_accounts,
            closed_accounts: summary.closed_accounts,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthSummariesBody {
    data: Vec<MonthSummaryData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthAccountRefData {
    id: Uuid,
    name: String,
    /// `bank`, `cash` or `card`
    #[schema(example = "bank")]
    kind: &'static str,
    removed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthStatementData {
    uploaded_at: DateTime<Utc>,
    #[schema(required = true)]
    uploaded_by_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LiveCloseData {
    id: Uuid,
    closed_at: DateTime<Utc>,
    #[schema(required = true)]
    closed_by_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthAccountData {
    account: MonthAccountRefData,
    /// `with_statement` or `without_statement`
    #[schema(example = "with_statement")]
    statement_mode: &'static str,
    required: bool,
    #[schema(required = true, example = "2026-07")]
    first_close_month: Option<String>,
    #[schema(required = true, example = "2026-10")]
    last_closed_month: Option<String>,
    /// The version `PATCH /accounts/{id}/close-settings` expects (0 while the account has the default)
    close_settings_version: i64,
    /// `open`, `reconciled`, `closed` or `reopened`
    #[schema(example = "open")]
    state: &'static str,
    #[schema(required = true)]
    statement: Option<MonthStatementData>,
    /// Always given, also above the 20-account cap
    balances: BalancesData,
    /// `balances.difference_cents`; null above the 20 `with_statement` accounts cap
    #[schema(required = true)]
    difference_cents: Option<i64>,
    /// Null unless `state` is `closed`
    #[schema(required = true)]
    close: Option<LiveCloseData>,
    /// Null only above the 20 `with_statement` accounts cap, where the account's own read has it
    #[schema(required = true)]
    can_close: Option<CanCloseData>,
    /// Null unless `state` is `closed`
    #[schema(required = true)]
    reopen_preview: Option<ReopenedMonthsData>,
}

impl MonthAccountData {
    fn of(view: &MonthAccountView) -> Self {
        let account = &view.account;
        Self {
            account: MonthAccountRefData {
                id: account.id,
                name: account.name.clone(),
                kind: account.kind.as_str(),
                removed: account.removed,
            },
            statement_mode: account.mode.as_str(),
            required: view.required,
            first_close_month: account.timeline.first_close_month.map(yyyy_mm),
            last_closed_month: account.last_closed_month.map(yyyy_mm),
            close_settings_version: account.settings_version,
            state: view.state.as_str(),
            statement: view.statement.as_ref().map(|statement| MonthStatementData {
                uploaded_at: statement.uploaded_at,
                uploaded_by_name: statement.uploaded_by_name.clone(),
            }),
            balances: BalancesData::of(&view.balances),
            difference_cents: view.difference,
            close: view.close.as_ref().map(|close| LiveCloseData {
                id: close.id,
                closed_at: close.closed_at,
                closed_by_name: close.closed_by_name.clone(),
            }),
            can_close: view.can_close.as_ref().map(CanCloseData::of),
            reopen_preview: view.reopen_preview.as_ref().map(ReopenedMonthsData::of),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReopenedPeriodData {
    /// Null when only the month was reopened
    #[schema(required = true)]
    account_name: Option<String>,
    /// `yyyy-MM`, ascending
    months: Vec<String>,
    reopened_at: DateTime<Utc>,
    #[schema(required = true)]
    reopened_by_name: Option<String>,
    /// Personal field
    reason: String,
}

impl ReopenedPeriodData {
    fn of(period: &ReopenedPeriod) -> Self {
        Self {
            account_name: period.account_name.clone(),
            months: period.months.iter().copied().map(yyyy_mm).collect(),
            reopened_at: period.reopened_at,
            reopened_by_name: period.reopened_by_name.clone(),
            reason: period.reason.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReopenedPeriodsBody {
    /// Newest first
    data: Vec<ReopenedPeriodData>,
}

#[utoipa::path(
    get,
    path = "/period-closes/reopened",
    operation_id = "finance_reopened_periods",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "Accounts and months reopened by another owner: every one not closed again, and those closed again in the last 7 days. Not paged", body = ReopenedPeriodsBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner, signed in (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopened(State(statements): StatementsState, actor: Actor) -> Response {
    match ListReopenedUseCase::new(statements.reader.clone(), statements.months.clone())
        .handle(&actor)
        .await
    {
        Ok(response) => Json(ReopenedPeriodsBody {
            data: response.data.iter().map(ReopenedPeriodData::of).collect(),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthLocksData {
    /// False until the stock lock ships (Q-21 (a)); the screen then shows the notice
    stock: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthMarkData {
    /// `sefaz_cancellation`
    #[schema(example = "sefaz_cancellation")]
    kind: &'static str,
    invoice_id: Uuid,
    #[schema(required = true)]
    invoice_number: Option<i64>,
    occurred_at: DateTime<Utc>,
}

impl MonthMarkData {
    fn of(mark: &MonthMarkEntry) -> Self {
        Self {
            kind: "sefaz_cancellation",
            invoice_id: mark.invoice_id,
            invoice_number: mark.invoice_number,
            occurred_at: mark.occurred_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangedMonthData {
    #[schema(example = "2026-11")]
    month: String,
    invoice_id: Uuid,
    #[schema(required = true)]
    invoice_number: Option<i64>,
    occurred_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangedMonthsBody {
    data: Vec<ChangedMonthData>,
}

#[utoipa::path(
    get,
    path = "/period-closes/changed",
    operation_id = "finance_changed_months",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "Notes canceled at SEFAZ in the last 7 days whose month is still closed, newest first. Not paged", body = ChangedMonthsBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner, signed in (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn changed(State(statements): StatementsState, actor: Actor) -> Response {
    match ListChangedUseCase::new(statements.months.clone())
        .handle(&actor)
        .await
    {
        Ok(marks) => Json(ChangedMonthsBody {
            data: marks
                .iter()
                .map(|mark| ChangedMonthData {
                    month: yyyy_mm(mark.month),
                    invoice_id: mark.invoice_id,
                    invoice_number: mark.invoice_number,
                    occurred_at: mark.occurred_at,
                })
                .collect(),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthHistoryData {
    /// `account_closed`, `account_reopened`, `month_closed`, `month_reopened` or `changed_after_close`
    #[schema(example = "month_closed")]
    kind: &'static str,
    at: DateTime<Utc>,
    #[schema(required = true)]
    by_name: Option<String>,
    #[schema(required = true)]
    account_name: Option<String>,
    /// Personal field; null for the assistant and for integration keys
    #[schema(required = true)]
    reason: Option<String>,
    #[schema(required = true)]
    invoice_number: Option<i64>,
}

impl MonthHistoryData {
    fn of(entry: &HistoryEntry) -> Self {
        Self {
            kind: entry.kind.as_str(),
            at: entry.at,
            by_name: entry.by_name.clone(),
            account_name: entry.account_name.clone(),
            reason: entry.reason.clone(),
            invoice_number: entry.invoice_number,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthDetailData {
    #[schema(example = "2026-11")]
    month: String,
    /// `open`, `closed` or `reopened`
    #[schema(example = "closed")]
    state: &'static str,
    /// Marks of the live close (Q-26 (a))
    changed_after_close: bool,
    #[schema(required = true)]
    closed_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    closed_by_name: Option<String>,
    locks: MonthLocksData,
    marks: Vec<MonthMarkData>,
    accounts: Vec<MonthAccountData>,
    /// Newest first
    history: Vec<MonthHistoryData>,
    /// Owners of the company (a count, no names), for the reopen dialogs
    #[schema(minimum = 1)]
    owner_count: u32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthDetailBody {
    data: MonthDetailData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MonthWriteBody {
    /// The month detail after the write; null when it could not be read after the committed write (busy, an error): the write stands and the client refetches `GET /period-closes/months/{month}`
    #[schema(required = true)]
    data: Option<MonthDetailData>,
}

impl MonthWriteBody {
    fn of(detail: Option<&MonthDetail>) -> Self {
        Self {
            data: detail.map(MonthDetailData::of),
        }
    }
}

impl MonthDetailBody {
    pub(super) fn of(detail: &MonthDetail) -> Self {
        Self {
            data: MonthDetailData::of(detail),
        }
    }
}

impl MonthDetailData {
    fn of(detail: &MonthDetail) -> Self {
        MonthDetailData {
            month: yyyy_mm(detail.month),
            state: detail.state.as_str(),
            changed_after_close: detail.changed_after_close,
            closed_at: detail.closed_at,
            closed_by_name: detail.closed_by_name.clone(),
            locks: MonthLocksData {
                stock: detail.stock_locked,
            },
            marks: detail.marks.iter().map(MonthMarkData::of).collect(),
            accounts: detail.accounts.iter().map(MonthAccountData::of).collect(),
            history: detail.history.iter().map(MonthHistoryData::of).collect(),
            owner_count: detail.owner_count,
        }
    }
}

#[utoipa::path(
    get,
    path = "/period-closes/months",
    operation_id = "finance_period_months",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(MonthsQuery),
    responses(
        (status = 200, description = "The months of the year with their state, newest first: from the current month back to the oldest month any account may close (the earliest first month to close, else the earliest opening date). At most 12 rows, not paged", body = MonthSummariesBody),
        (status = 400, description = "A malformed year (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "`invalid` (`year` outside 2000 to 2100)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(statements): StatementsState,
    actor: Actor,
    ApiQuery(query): ApiQuery<MonthsQuery>,
) -> Response {
    match ListMonthsUseCase::new(statements.months.clone())
        .handle(&actor, ListMonthsRequest { year: query.year })
        .await
    {
        Ok(response) => Json(MonthSummariesBody {
            data: response.data.iter().map(MonthSummaryData::of).collect(),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    get,
    path = "/period-closes/months/{month}",
    operation_id = "finance_period_month",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-11")),
    responses(
        (status = 200, description = "One month: its state, its accounts (each with what its buttons and dialogs need), what it locks, its marks and its history (reasons null for the assistant and integration keys)", body = MonthDetailBody),
        (status = 400, description = "A malformed month (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A future month (`not_found`)", body = ErrorBody),
        (status = 422, description = "`invalid` (`month` outside 2000 to 2100)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Two reconciliation reads of this company already running for 5 s (`timeout`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath(month_text): ApiPath<String>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match GetMonthUseCase::new(statements.reader.clone(), statements.months.clone())
        .handle(&actor, GetMonthRequest { month })
        .await
    {
        Ok(response) => Json(MonthDetailBody::of(&response.data)).into_response(),
        Err(error) => refused(error),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReopenMonthBody {
    /// Trimmed, 10 to 5,000 characters, no line breaks or control characters
    #[schema(
        min_length = 10,
        max_length = 5000,
        example = "Nota de compra de outubro chegou atrasada."
    )]
    reason: String,
}

#[utoipa::path(
    post,
    path = "/period-closes/months/{month}/close",
    operation_id = "finance_month_close",
    tag = "finance",
    security(("session" = [])),
    params(("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-11")),
    responses(
        (status = 200, description = "\"Fechar mês\": the month closed by hand (cause `manual`) when every required account is closed; answers the month detail", body = MonthWriteBody),
        (status = 400, description = "A malformed month (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 409, description = "`period_already_closed`; `conflict` (a lock timeout or a deadlock: nothing written, try again)", body = ErrorBody),
        (status = 422, description = "`month_accounts_open` (the message names the open required accounts); `period_not_ended`; `invalid` (`month` outside 2000 to 2100, before the oldest month any account may close, or a company without accounts)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath(month_text): ApiPath<String>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match CloseMonthUseCase::new(statements.reader.clone(), statements.months.clone())
        .handle(&actor, CloseMonthRequest { month })
        .await
    {
        Ok(response) => Json(MonthWriteBody::of(response.data.as_ref())).into_response(),
        Err(error) => refused(error),
    }
}

#[utoipa::path(
    post,
    path = "/period-closes/months/{month}/reopen",
    operation_id = "finance_month_reopen",
    tag = "finance",
    security(("session" = [])),
    params(("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-11")),
    request_body = ReopenMonthBody,
    responses(
        (status = 200, description = "\"Reabrir mês\": only this month's lock lifts; its accounts and every later month stay closed. Answers the month detail", body = MonthWriteBody),
        (status = 400, description = "A malformed month or body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 409, description = "`period_not_closed` (already reopened, or never closed); `conflict` (a lock timeout or a deadlock)", body = ErrorBody),
        (status = 422, description = "`invalid` (`reason`: 10 to 5,000 characters, no control characters; `month` outside 2000 to 2100)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath(month_text): ApiPath<String>,
    ApiJson(body): ApiJson<ReopenMonthBody>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match ReopenMonthUseCase::new(statements.reader.clone(), statements.months.clone())
        .handle(
            &actor,
            ReopenMonthRequest {
                month,
                reason: body.reason,
            },
        )
        .await
    {
        Ok(response) => Json(MonthWriteBody::of(response.data.as_ref())).into_response(),
        Err(error) => refused(error),
    }
}
