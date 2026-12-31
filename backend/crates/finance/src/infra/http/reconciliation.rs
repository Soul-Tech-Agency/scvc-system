use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, IdempotentJson, error_response};
use utoipa::ToSchema;
use uuid::Uuid;

use super::contract_attachment::bad_request;
use super::statement::{StatementsState, month};
use crate::application::usecases::bank_statement::matches::{
    CreateMatchRequest, CreateMatchUseCase, RemoveMatchRequest, RemoveMatchUseCase,
};
use crate::application::usecases::bank_statement::post_line::{
    PostStatementLineRequest, PostStatementLineUseCase,
};
use crate::application::usecases::bank_statement::read_gate::is_busy;
use crate::application::usecases::bank_statement::reconciliation::{
    Balances, GetReconciliationRequest, GetReconciliationUseCase, LineRow, MatchRow,
    ReconciliationView, ReopenPreview, SystemRow,
};
use crate::enterprise::statement::close_check::CloseBlock;
use crate::enterprise::statement::ofx::fields::memo_display;
use crate::enterprise::statement::reconcile::ListTotal;

fn busy() -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "timeout",
        "A requisição demorou demais. Tente novamente em instantes.",
    )
}

pub(super) fn refused(error: shared_kernel::UseCaseError) -> Response {
    if is_busy(&error) {
        busy()
    } else {
        error.into_response()
    }
}

fn yyyy_mm(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementLineData {
    id: Uuid,
    posted_on: NaiveDate,
    #[schema(example = -4700)]
    amount_cents: i64,
    /// As received (only the safety cleaning, NFC, at most 255 characters); personal data
    memo: String,
    /// The memo without trailing whitespace and hyphens and without leading whitespace
    memo_display: String,
    /// Candidate transaction ids when the line has no automatic match; empty otherwise
    #[schema(max_items = 10)]
    suggestions: Vec<Uuid>,
    /// More than 10 candidates
    suggestions_truncated: bool,
}

impl StatementLineData {
    fn of(row: &LineRow) -> Self {
        Self {
            id: row.line.id,
            posted_on: row.line.posted_on,
            amount_cents: row.line.amount,
            memo: row.line.memo.clone(),
            memo_display: memo_display(&row.line.memo).to_string(),
            suggestions: row.suggestions.clone(),
            suggestions_truncated: row.suggestions_truncated,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SystemRowData {
    transaction_id: Uuid,
    occurred_on: NaiveDate,
    /// Signed: in +, out -
    #[schema(example = -4700)]
    amount_cents: i64,
    /// `manual`, `settlement`, `transfer`, `intercompany`, `card_bill` (the payment of a credit card's bill), `card_refund` (a refund on a credit card) or `credit_return` (a customer's credit given back)
    #[schema(example = "settlement")]
    origin: &'static str,
    description: String,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true)]
    partner_name: Option<String>,
    /// Transfer rows: the other side's account, also when removed; null otherwise
    #[schema(required = true)]
    counterpart_account_id: Option<Uuid>,
    #[schema(required = true)]
    counterpart_account_name: Option<String>,
    #[schema(required = true)]
    category_name: Option<String>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    /// Only `true`: a payroll line, for who may not see it; the description is "Pagamento de pessoal", without the partner, the category and the title
    #[serde(skip_serializing_if = "Option::is_none")]
    payroll_hidden: Option<bool>,
}

impl SystemRowData {
    fn of(row: &SystemRow) -> Self {
        Self {
            transaction_id: row.entry.id,
            occurred_on: row.entry.occurred_on,
            amount_cents: row.entry.amount,
            origin: row.entry.origin.as_str(),
            description: row.entry.description.clone(),
            partner_id: row.entry.partner_id.filter(|_| row.partner_name.is_some()),
            partner_name: row.partner_name.clone(),
            counterpart_account_id: row.entry.counterpart_account_id,
            counterpart_account_name: row.entry.counterpart_account_name.clone(),
            category_name: row.entry.category_name.clone(),
            title_id: row.entry.title_id,
            payroll_hidden: row.payroll_hidden.then_some(true),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementMatchData {
    /// Manual: the match's id; automatic: the line's id
    match_id: Uuid,
    /// `automatic` or `manual`
    #[schema(example = "manual")]
    kind: &'static str,
    #[schema(required = true)]
    created_by_name: Option<String>,
    #[schema(required = true)]
    created_at: Option<DateTime<Utc>>,
    lines: Vec<StatementLineData>,
    transactions: Vec<SystemRowData>,
}

impl StatementMatchData {
    fn of(row: &MatchRow) -> Self {
        Self {
            match_id: row.id,
            kind: row.kind.as_str(),
            created_by_name: row.created_by_name.clone(),
            created_at: row.created_at(),
            lines: row.lines.iter().map(StatementLineData::of).collect(),
            transactions: row.transactions.iter().map(SystemRowData::of).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ListTotalData {
    count: usize,
    total_cents: i64,
}

impl ListTotalData {
    fn of(total: &ListTotal) -> Self {
        Self {
            count: total.count,
            total_cents: total.total,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BalancesData {
    /// The month's last day
    as_of: NaiveDate,
    /// The compared balance (ledger of the last day, or typed); null while there is none, and always null for `without_statement`
    #[schema(required = true)]
    statement_cents: Option<i64>,
    /// Opening balance plus the live transactions up to `as_of`
    system_cents: i64,
    /// Statement minus system; null while `statement_cents` is null
    #[schema(required = true)]
    difference_cents: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CanCloseData {
    ok: bool,
    /// `period_not_reconciled`, `statement_missing`, `statement_balance_missing`, `period_close_order`, `first_close_month_missing`, `period_not_ended` or `period_already_closed`
    #[schema(required = true)]
    reason: Option<&'static str>,
    /// For `period_not_reconciled`: items in both falta lists
    #[schema(required = true)]
    differences: Option<usize>,
    #[schema(required = true)]
    difference_cents: Option<i64>,
    /// For `period_close_order`: the account's next month to close, `yyyy-MM`; null when the month is before the first month to close
    #[schema(required = true)]
    month: Option<String>,
}

impl BalancesData {
    pub(super) fn of(balances: &Balances) -> Self {
        Self {
            as_of: balances.as_of,
            statement_cents: balances.statement,
            system_cents: balances.system,
            difference_cents: balances.difference,
        }
    }
}

impl CanCloseData {
    pub(super) fn of(check: &Result<(), CloseBlock>) -> Self {
        let block = check.err();
        let (differences, difference_cents) = match block {
            Some(CloseBlock::PeriodNotReconciled {
                differences,
                difference,
            }) => (Some(differences), Some(difference)),
            _ => (None, None),
        };
        Self {
            ok: block.is_none(),
            reason: block.map(|block| block.code()),
            differences,
            difference_cents,
            month: match block {
                Some(CloseBlock::PeriodCloseOrder { month }) => month.map(yyyy_mm),
                _ => None,
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountPeriodCloseData {
    pub(super) id: Uuid,
    pub(super) account_id: Uuid,
    #[schema(example = "2026-07")]
    pub(super) month: String,
    pub(super) closed_at: DateTime<Utc>,
    #[schema(required = true)]
    pub(super) closed_by_name: Option<String>,
    pub(super) system_balance_cents: i64,
    pub(super) compared_balance_cents: i64,
    /// `ledger`, `typed`, `counted` or `bill` (the printed total of a credit card's bill)
    pub(super) compared_source: String,
    /// True when this close also closed the month
    pub(super) month_closed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReopenedMonthsData {
    /// `yyyy-MM`, ascending, the month first
    pub(super) account_months: Vec<String>,
    /// `yyyy-MM`, ascending
    pub(super) company_months: Vec<String>,
}

impl ReopenedMonthsData {
    pub(super) fn of(preview: &ReopenPreview) -> Self {
        Self {
            account_months: preview
                .account_months
                .iter()
                .copied()
                .map(yyyy_mm)
                .collect(),
            company_months: preview
                .company_months
                .iter()
                .copied()
                .map(yyyy_mm)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReconciliationAccountData {
    id: Uuid,
    name: String,
    /// `bank`, `cash` or `card`
    #[schema(example = "bank")]
    kind: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReconciliationStatementData {
    id: Uuid,
    uploaded_at: DateTime<Utc>,
    #[schema(required = true)]
    uploaded_by_name: Option<String>,
    line_count: usize,
    period_start: NaiveDate,
    period_end: NaiveDate,
    /// `file` or `typed`; null while the statement has no balance of the month's last day
    #[schema(required = true)]
    balance_source: Option<&'static str>,
    #[schema(required = true)]
    balance_typed_by_name: Option<String>,
    retain_until: NaiveDate,
    version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementReconciliationData {
    account: ReconciliationAccountData,
    #[schema(example = "2026-07")]
    month: String,
    /// `open`, `reconciled`, `closed` or `reopened`
    #[schema(example = "open")]
    state: &'static str,
    /// `with_statement` or `without_statement`
    #[schema(example = "with_statement")]
    statement_mode: &'static str,
    #[schema(required = true)]
    statement: Option<ReconciliationStatementData>,
    balances: BalancesData,
    matched: Vec<StatementMatchData>,
    matched_total: ListTotalData,
    missing_in_system: Vec<StatementLineData>,
    missing_in_system_total: ListTotalData,
    missing_in_statement: Vec<SystemRowData>,
    missing_in_statement_total: ListTotalData,
    /// The live close; null unless `state` is `closed`
    #[schema(required = true)]
    close: Option<AccountPeriodCloseData>,
    can_close: CanCloseData,
    /// Null unless `state` is `closed`
    #[schema(required = true)]
    reopen_preview: Option<ReopenedMonthsData>,
    /// Owners of the company (a count, no names)
    #[schema(minimum = 1)]
    owner_count: u32,
}

impl StatementReconciliationData {
    pub fn of(view: &ReconciliationView) -> Self {
        Self {
            account: ReconciliationAccountData {
                id: view.account.id(),
                name: view.account.name().to_string(),
                kind: view.account.kind().as_str(),
            },
            month: yyyy_mm(view.month),
            state: view.state.as_str(),
            statement_mode: view.statement_mode.as_str(),
            statement: view.statement.as_ref().map(|summary| {
                let statement = &summary.statement;
                ReconciliationStatementData {
                    id: statement.id(),
                    uploaded_at: statement.uploaded_at(),
                    uploaded_by_name: summary.uploaded_by_name.clone(),
                    line_count: statement.lines().len(),
                    period_start: statement.period_start(),
                    period_end: statement.period_end(),
                    balance_source: statement
                        .compared_balance()
                        .map(|(_, source)| source.as_str()),
                    balance_typed_by_name: summary.balance_typed_by_name.clone(),
                    retain_until: statement.retain_until(),
                    version: statement.version(),
                }
            }),
            balances: BalancesData {
                as_of: view.balances.as_of,
                statement_cents: view.balances.statement,
                system_cents: view.balances.system,
                difference_cents: view.balances.difference,
            },
            matched: view.matched.iter().map(StatementMatchData::of).collect(),
            matched_total: ListTotalData::of(&view.matched_total),
            missing_in_system: view
                .missing_in_system
                .iter()
                .map(StatementLineData::of)
                .collect(),
            missing_in_system_total: ListTotalData::of(&view.missing_in_system_total),
            missing_in_statement: view
                .missing_in_statement
                .iter()
                .map(SystemRowData::of)
                .collect(),
            missing_in_statement_total: ListTotalData::of(&view.missing_in_statement_total),
            close: view.close.as_ref().map(|close| AccountPeriodCloseData {
                id: close.record.id,
                account_id: view.account.id(),
                month: yyyy_mm(close.record.month),
                closed_at: close.record.closed_at,
                closed_by_name: close.closed_by_name.clone(),
                system_balance_cents: close.record.system_balance,
                compared_balance_cents: close.record.compared_balance,
                compared_source: close.record.compared_source.clone(),
                month_closed: close.month_closed,
            }),
            can_close: CanCloseData::of(&view.can_close),
            reopen_preview: view
                .reopen_preview
                .as_ref()
                .map(|preview| ReopenedMonthsData {
                    account_months: preview
                        .account_months
                        .iter()
                        .copied()
                        .map(yyyy_mm)
                        .collect(),
                    company_months: preview
                        .company_months
                        .iter()
                        .copied()
                        .map(yyyy_mm)
                        .collect(),
                }),
            owner_count: view.owner_count,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementReconciliationBody {
    data: StatementReconciliationData,
}

impl StatementReconciliationBody {
    fn of(view: &ReconciliationView) -> Self {
        Self {
            data: StatementReconciliationData::of(view),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementMatchResultBody {
    #[schema(required = true)]
    data: Option<StatementReconciliationData>,
}

impl StatementMatchResultBody {
    fn of(view: Option<&ReconciliationView>) -> Self {
        Self {
            data: view.map(StatementReconciliationData::of),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateStatementMatchBody {
    #[schema(min_items = 1, max_items = 50)]
    line_ids: Vec<Uuid>,
    #[schema(min_items = 1, max_items = 50)]
    transaction_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PostStatementLineBody {
    category_id: Uuid,
    #[schema(example = "TARIFA PACOTE")]
    description: String,
    planting_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/accounts/{id}/reconciliations/{month}",
    operation_id = "finance_reconciliation_get",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-07"),
    ),
    responses(
        (status = 200, description = "The statement summary, the balances, the three lists and the matches of (account, month); automatic matches are computed on each read. One bounded document, not paged", body = StatementReconciliationBody),
        (status = 400, description = "A malformed month (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:reconcile` or `bank_statement:create`, or `transaction:read` or `account:read`; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "`reconciliation_too_large` (over 10.000 system rows or 50.000 candidate pairs), `period_not_ended`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Two reconciliation reads of this company already running for 5 s (`timeout`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath((id, month_text)): ApiPath<(Uuid, String)>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match GetReconciliationUseCase::new(statements.reader.clone())
        .handle(
            &actor,
            GetReconciliationRequest {
                account_id: id,
                month,
            },
        )
        .await
    {
        Ok(response) => Json(StatementReconciliationBody::of(&response.data)).into_response(),
        Err(error) => refused(error),
    }
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/reconciliations/{month}/lines/{line_id}/transaction",
    operation_id = "finance_statement_line_post",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-07"),
        ("line_id" = Uuid, Path, description = "The statement line's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per line, sent again with every retry of the same request. For 7 days, the same key and body answer what the first request saved, and save nothing"),
    ),
    request_body = PostStatementLineBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the reconciliation as it is now; nothing is saved. `data` is null when it could not be read (busy, too large)", body = StatementMatchResultBody),
        (status = 201, description = "The reconciliation after the entry and its match, saved together; `data` is null when it could not be read after the write (busy, too large)", body = StatementMatchResultBody),
        (status = 400, description = "A malformed month, body or `Idempotency-Key` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:reconcile`, `transaction:create`, `transaction:read` or `account:read`; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account, category or plantio in the company, or no statement for the month (`not_found`); the line is not in the month's statement (`statement_line_gone`)", body = ErrorBody),
        (status = 409, description = "The line already in a match, by hand or automatic (`already_matched`); an entry taken off this line by an undo, of any kind, day or value, while nothing matches it (`line_already_posted`); the account or the category removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`period_closed`; an income category on an out line, or an expense one on an in line (`category_kind_mismatch`); a date before the account's opening or invalid data (`invalid`, with `field`), such as a plantio on an in line (`planting_id`); the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the entry was removed since (`idempotency_record_removed`); `reconciliation_too_large`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Two reconciliation reads of this company already running for 5 s (`timeout`)", body = ErrorBody),
    )
)]
pub async fn post_line(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath((id, month_text, line_id)): ApiPath<(Uuid, String, Uuid)>,
    IdempotentJson(body, retry): IdempotentJson<PostStatementLineBody>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match PostStatementLineUseCase::new(
        statements.repositories.clone(),
        statements.plantings.clone(),
        statements.reader.clone(),
    )
    .handle(
        &actor,
        PostStatementLineRequest {
            account_id: id,
            month,
            line_id,
            category_id: body.category_id,
            description: body.description,
            planting_id: body.planting_id,
            retry,
        },
    )
    .await
    {
        Ok(response) => (
            if response.replayed {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            },
            Json(StatementMatchResultBody::of(response.data.as_ref())),
        )
            .into_response(),
        Err(error) => refused(error),
    }
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/reconciliations/{month}/matches",
    operation_id = "finance_statement_match_create",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-07"),
    ),
    request_body = CreateStatementMatchBody,
    responses(
        (status = 201, description = "The reconciliation after the manual match; `data` is null when it could not be read after the write (busy, too large)", body = StatementMatchResultBody),
        (status = 400, description = "A malformed month or body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:reconcile`, `transaction:read` or `account:read`; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company, or no statement for the month (`not_found`)", body = ErrorBody),
        (status = 409, description = "A line or transaction already in a manual match (`already_matched`), or one changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`match_totals_differ`; `invalid` (an empty side, more than 50 ids on a side, n:m, or an id that is not a line of this statement or a live transaction of the account in the month); `period_closed`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Two reconciliation reads of this company already running for 5 s (`timeout`)", body = ErrorBody),
    )
)]
pub async fn create_match(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath((id, month_text)): ApiPath<(Uuid, String)>,
    ApiJson(body): ApiJson<CreateStatementMatchBody>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match CreateMatchUseCase::new(statements.reader.clone())
        .handle(
            &actor,
            CreateMatchRequest {
                account_id: id,
                month,
                line_ids: body.line_ids,
                transaction_ids: body.transaction_ids,
            },
        )
        .await
    {
        Ok(response) => (
            StatusCode::CREATED,
            Json(StatementMatchResultBody::of(response.data.as_ref())),
        )
            .into_response(),
        Err(error) => refused(error),
    }
}

#[utoipa::path(
    delete,
    path = "/accounts/{id}/reconciliations/{month}/matches/{match_id}",
    operation_id = "finance_statement_match_remove",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-07"),
        ("match_id" = Uuid, Path, description = "A manual match's id, or the line's id of an automatic match"),
    ),
    responses(
        (status = 200, description = "The reconciliation after the undo; an automatic pair is not proposed again while the statement lasts; `data` is null when it could not be read after the write (busy, too large)", body = StatementMatchResultBody),
        (status = 400, description = "A malformed month or id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:reconcile`, `transaction:read` or `account:read`; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account, statement or match (`not_found`)", body = ErrorBody),
        (status = 409, description = "The pair changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`period_closed`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Two reconciliation reads of this company already running for 5 s (`timeout`)", body = ErrorBody),
    )
)]
pub async fn remove_match(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath((id, month_text, match_id)): ApiPath<(Uuid, String, Uuid)>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match RemoveMatchUseCase::new(statements.reader.clone())
        .handle(
            &actor,
            RemoveMatchRequest {
                account_id: id,
                month,
                match_id,
            },
        )
        .await
    {
        Ok(response) => Json(StatementMatchResultBody::of(response.data.as_ref())).into_response(),
        Err(error) => refused(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(value: &serde_json::Value) -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_row_gives_the_partners_id_only_beside_the_name() {
        use crate::application::repositories::traits::bank_statement_repository::{
            SystemEntry, SystemOrigin,
        };

        let partner_id = Uuid::now_v7();
        let mut row = SystemRow {
            entry: SystemEntry {
                id: Uuid::now_v7(),
                occurred_on: NaiveDate::from_ymd_opt(2026, 7, 27).unwrap(),
                amount: 900,
                origin: SystemOrigin::Settlement,
                description: "Recebimento".to_string(),
                category_name: None,
                counterpart_account_id: None,
                counterpart_account_name: None,
                title_id: None,
                partner_id: Some(partner_id),
            },
            partner_name: Some("Cooperativa".to_string()),
            payroll_hidden: false,
        };
        assert_eq!(SystemRowData::of(&row).partner_id, Some(partner_id));
        row.partner_name = None;
        assert_eq!(SystemRowData::of(&row).partner_id, None);
    }

    #[tokio::test]
    async fn the_body_has_exactly_the_fields_of_the_contract() {
        use crate::application::repositories::fakes::bank_statement_repository::FakeEntry;
        use crate::application::repositories::traits::bank_statement_repository::{
            SystemEntry, SystemOrigin,
        };
        use crate::application::usecases::bank_statement::upload::tests::Bench;

        let bench = Bench::new();
        let (company_id, account_id) = (bench.company_id, bench.account.id());
        bench.repository.with(|state| {
            for (day, amount) in [(27, -4_700), (3, 900)] {
                state.entries.push(FakeEntry {
                    company_id,
                    account_id,
                    entry: SystemEntry {
                        id: Uuid::now_v7(),
                        occurred_on: NaiveDate::from_ymd_opt(2026, 7, day).unwrap(),
                        amount,
                        origin: SystemOrigin::Transfer,
                        description: "Transferência".to_string(),
                        category_name: None,
                        counterpart_account_id: Some(Uuid::nil()),
                        counterpart_account_name: Some("Caixa".to_string()),
                        title_id: None,
                        partner_id: None,
                    },
                });
            }
        });
        let uploaded = bench.upload_sample(&bench.owner()).await.unwrap();
        let view = uploaded.data.reconciliation.unwrap();
        let body = serde_json::to_value(StatementReconciliationBody::of(&view)).unwrap();
        assert_eq!(keys(&body), sorted(&["data"]));
        let data = &body["data"];
        assert_eq!(
            keys(data),
            sorted(&[
                "account",
                "month",
                "state",
                "statement_mode",
                "statement",
                "balances",
                "matched",
                "matched_total",
                "missing_in_system",
                "missing_in_system_total",
                "missing_in_statement",
                "missing_in_statement_total",
                "close",
                "can_close",
                "reopen_preview",
                "owner_count",
            ])
        );
        assert_eq!(keys(&data["account"]), sorted(&["id", "name", "kind"]));
        assert_eq!(
            keys(&data["statement"]),
            sorted(&[
                "id",
                "uploaded_at",
                "uploaded_by_name",
                "line_count",
                "period_start",
                "period_end",
                "balance_source",
                "balance_typed_by_name",
                "retain_until",
                "version",
            ])
        );
        assert_eq!(
            keys(&data["balances"]),
            sorted(&[
                "as_of",
                "statement_cents",
                "system_cents",
                "difference_cents"
            ])
        );
        assert_eq!(
            keys(&data["can_close"]),
            sorted(&["ok", "reason", "differences", "difference_cents", "month"])
        );
        assert_eq!(
            keys(&data["matched_total"]),
            sorted(&["count", "total_cents"])
        );
        let matched = &data["matched"][0];
        assert_eq!(
            keys(matched),
            sorted(&[
                "match_id",
                "kind",
                "created_by_name",
                "created_at",
                "lines",
                "transactions",
            ])
        );
        assert_eq!(matched["kind"], "automatic");
        assert_eq!(
            keys(&matched["lines"][0]),
            sorted(&[
                "id",
                "posted_on",
                "amount_cents",
                "memo",
                "memo_display",
                "suggestions",
                "suggestions_truncated",
            ])
        );
        assert_eq!(
            matched["lines"][0]["memo_display"],
            "CESTA DE RELACIONAMENTO"
        );
        assert_eq!(
            keys(&data["missing_in_statement"][0]),
            sorted(&[
                "transaction_id",
                "occurred_on",
                "amount_cents",
                "origin",
                "description",
                "partner_id",
                "partner_name",
                "counterpart_account_id",
                "counterpart_account_name",
                "category_name",
                "title_id",
            ])
        );
        assert_eq!(data["missing_in_statement"][0]["origin"], "transfer");
        assert_eq!(data["month"], "2026-07");
        assert!(data["close"].is_null() && data["reopen_preview"].is_null());
    }

    #[test]
    fn a_busy_gate_answers_503_timeout() {
        let response = refused(crate::application::usecases::bank_statement::read_gate::busy());
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let other = refused(shared_kernel::UseCaseError::NotFound("account"));
        assert_eq!(other.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn can_close_names_the_reason_and_its_figures() {
        let blocked = CanCloseData::of(&Err(CloseBlock::PeriodNotReconciled {
            differences: 3,
            difference: -500,
        }));
        assert!(!blocked.ok);
        assert_eq!(blocked.reason, Some("period_not_reconciled"));
        assert_eq!(blocked.differences, Some(3));
        assert_eq!(blocked.difference_cents, Some(-500));
        let order = CanCloseData::of(&Err(CloseBlock::PeriodCloseOrder {
            month: NaiveDate::from_ymd_opt(2026, 6, 1),
        }));
        assert_eq!(order.month.as_deref(), Some("2026-06"));
        let ok = CanCloseData::of(&Ok(()));
        assert!(ok.ok && ok.reason.is_none() && ok.month.is_none());
    }
}
