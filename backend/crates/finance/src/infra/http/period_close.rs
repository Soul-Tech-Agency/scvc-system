use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use utoipa::ToSchema;
use uuid::Uuid;

use super::account::AccountData;
use super::contract_attachment::bad_request;
use super::reconciliation::{AccountPeriodCloseData, ReopenedMonthsData};
use super::statement::{StatementsState, month};
use crate::application::usecases::period_close::close::{
    AccountPeriodCloseView, CloseAccountPeriodRequest, CloseAccountPeriodUseCase,
};
use crate::application::usecases::period_close::reopen::{
    ReopenAccountPeriodRequest, ReopenAccountPeriodUseCase, ReopenedMonths,
};
use crate::application::usecases::period_close::settings::{
    UpdateCloseSettingsRequest, UpdateCloseSettingsResponse, UpdateCloseSettingsUseCase,
};

fn yyyy_mm(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCloseSettingsBody {
    /// `with_statement` (bank accounts only) or `without_statement`; unchanged when absent
    #[schema(example = "without_statement")]
    statement_mode: Option<String>,
    /// The first month to close, `yyyy-MM`; unchanged when absent
    #[schema(example = "2026-10")]
    first_close_month: Option<String>,
    /// The settings version read (`close_settings_version`; 0 while the account has the default)
    version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountCloseSettingsData {
    #[serde(flatten)]
    account: AccountData,
    /// The first live transaction's date; `null` when none
    #[schema(required = true)]
    first_transaction_on: Option<NaiveDate>,
    /// `with_statement` or `without_statement`
    #[schema(example = "without_statement")]
    statement_mode: &'static str,
    /// `yyyy-MM`; null while not chosen
    #[schema(required = true, example = "2026-10")]
    first_close_month: Option<String>,
    /// `yyyy-MM` of the account's last live close; null without one
    #[schema(required = true)]
    last_closed_month: Option<String>,
    /// The version the next `PATCH /accounts/{id}/close-settings` expects
    close_settings_version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountCloseSettingsBody {
    data: AccountCloseSettingsData,
}

impl AccountCloseSettingsBody {
    fn of(response: &UpdateCloseSettingsResponse) -> Self {
        let settings = &response.settings;
        Self {
            data: AccountCloseSettingsData {
                account: AccountData::from(&response.account),
                first_transaction_on: response.first_transaction_on,
                statement_mode: settings.statement_mode.as_str(),
                first_close_month: settings.first_close_month.map(yyyy_mm),
                last_closed_month: settings.last_closed_month.map(yyyy_mm),
                close_settings_version: settings.version,
            },
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseAccountPeriodBody {
    /// The month to close, `yyyy-MM`
    #[schema(example = "2026-11")]
    month: String,
    /// Required for `without_statement`; refused (`invalid`) for `with_statement`
    #[schema(example = 1_320_000)]
    counted_balance_cents: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountPeriodCloseBody {
    data: AccountPeriodCloseData,
}

impl AccountPeriodCloseBody {
    fn of(view: &AccountPeriodCloseView) -> Self {
        Self {
            data: AccountPeriodCloseData {
                id: view.record.id,
                account_id: view.account_id,
                month: yyyy_mm(view.record.month),
                closed_at: view.record.closed_at,
                closed_by_name: view.closed_by_name.clone(),
                system_balance_cents: view.record.system_balance,
                compared_balance_cents: view.record.compared_balance,
                compared_source: view.record.compared_source.clone(),
                month_closed: view.month_closed,
            },
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReopenAccountPeriodBody {
    /// Trimmed, 10 to 200 characters, no line breaks or control characters
    #[schema(
        min_length = 10,
        max_length = 200,
        example = "Nota de compra de outubro chegou atrasada."
    )]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReopenedMonthsBody {
    data: ReopenedMonthsData,
}

impl ReopenedMonthsBody {
    fn of(months: &ReopenedMonths) -> Self {
        Self {
            data: ReopenedMonthsData {
                account_months: months.account_months.iter().copied().map(yyyy_mm).collect(),
                company_months: months.company_months.iter().copied().map(yyyy_mm).collect(),
            },
        }
    }
}

#[utoipa::path(
    patch,
    path = "/accounts/{id}/close-settings",
    operation_id = "finance_account_close_settings",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The account's id")),
    request_body = UpdateCloseSettingsBody,
    responses(
        (status = 200, description = "The account with its close settings", body = AccountCloseSettingsBody),
        (status = 400, description = "A malformed body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The settings changed meanwhile (`conflict`, version)", body = ErrorBody),
        (status = 422, description = "`close_settings_locked` (the account has a closed month, or leaving the statement while one was sent); `invalid` (`with_statement` on a cash or card account, a malformed month or mode)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update_settings(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateCloseSettingsBody>,
) -> Response {
    let usecase = UpdateCloseSettingsUseCase::new(
        statements.reader.statements().clone(),
        statements.closes.clone(),
        statements.accounts.clone(),
    );
    match usecase
        .handle(
            &actor,
            UpdateCloseSettingsRequest {
                account_id: id,
                statement_mode: body.statement_mode,
                first_close_month: body.first_close_month,
                version: body.version,
            },
        )
        .await
    {
        Ok(response) => Json(AccountCloseSettingsBody::of(&response)).into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/period-closes",
    operation_id = "finance_account_period_close",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The account's id")),
    request_body = CloseAccountPeriodBody,
    responses(
        (status = 201, description = "The close of (account, month), checked again under the lock on current data", body = AccountPeriodCloseBody),
        (status = 400, description = "A malformed month or body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "`period_already_closed`; `conflict` (the checked data changed before the lock, a lock timeout or a deadlock: nothing written, try again)", body = ErrorBody),
        (status = 422, description = "`period_not_reconciled`; `counted_balance_differs`; `period_close_order`; `first_close_month_missing`; `period_not_ended`; `invalid` (`counted_balance_cents` missing, refused or above the cap)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Two reconciliation reads of this company already running for 5 s (`timeout`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CloseAccountPeriodBody>,
) -> Response {
    let Some(month) = month(&body.month) else {
        return bad_request();
    };
    match CloseAccountPeriodUseCase::new(statements.reader.clone(), statements.closes.clone())
        .handle(
            &actor,
            CloseAccountPeriodRequest {
                account_id: id,
                month,
                counted_balance_cents: body.counted_balance_cents,
            },
        )
        .await
    {
        Ok(response) => (
            StatusCode::CREATED,
            Json(AccountPeriodCloseBody::of(&response.data)),
        )
            .into_response(),
        Err(error) => super::reconciliation::refused(error),
    }
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/period-closes/{month}/reopen",
    operation_id = "finance_account_period_reopen",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-11"),
    ),
    request_body = ReopenAccountPeriodBody,
    responses(
        (status = 200, description = "The months reopened: the account's live closes from the month on, and the company's live month closes among them", body = ReopenedMonthsBody),
        (status = 400, description = "A malformed month or body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "`period_not_closed` (already reopened, or never closed); `conflict` (the closes changed before the lock, a lock timeout or a deadlock)", body = ErrorBody),
        (status = 422, description = "`invalid` (`reason`: 10 to 200 characters, no control characters)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath((id, month_text)): ApiPath<(Uuid, String)>,
    ApiJson(body): ApiJson<ReopenAccountPeriodBody>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    let usecase = ReopenAccountPeriodUseCase::new(
        statements.reader.statements().clone(),
        statements.closes.clone(),
    );
    match usecase
        .handle(
            &actor,
            ReopenAccountPeriodRequest {
                account_id: id,
                month,
                reason: body.reason,
            },
        )
        .await
    {
        Ok(response) => Json(ReopenedMonthsBody::of(&response.data)).into_response(),
        Err(error) => error.into_response(),
    }
}
