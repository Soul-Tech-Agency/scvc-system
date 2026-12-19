use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, error_response};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use utoipa::ToSchema;
use uuid::Uuid;

use super::contract_attachment::bad_request;
use super::statement::{StatementsState, month};
use crate::application::usecases::bank_statement::matches::{
    CreateMatchRequest, CreateMatchUseCase, RemoveMatchRequest, RemoveMatchUseCase,
};
use crate::application::usecases::bank_statement::reconciliation::{
    GetReconciliationRequest, GetReconciliationUseCase, LineRow, MatchRow, ReconciliationView,
    SystemRow,
};
use crate::enterprise::statement::close_check::CloseBlock;
use crate::enterprise::statement::ofx::fields::memo_display;
use crate::enterprise::statement::reconcile::ListTotal;

const READS_AT_ONCE: usize = 2;
const READ_WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct ReadGate {
    companies: Mutex<HashMap<Uuid, Arc<Semaphore>>>,
}

impl ReadGate {
    pub async fn enter(&self, company_id: Uuid) -> Option<OwnedSemaphorePermit> {
        let semaphore = {
            let mut companies = self
                .companies
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            companies
                .entry(company_id)
                .or_insert_with(|| Arc::new(Semaphore::new(READS_AT_ONCE)))
                .clone()
        };
        tokio::time::timeout(READ_WAIT, semaphore.acquire_owned())
            .await
            .ok()?
            .ok()
    }
}

fn busy() -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "timeout",
        "A requisição demorou demais. Tente novamente em instantes.",
    )
}

fn yyyy_mm(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementLineData {
    id: Uuid,
    posted_on: NaiveDate,
    #[schema(example = -5200)]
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
    #[schema(example = -5200)]
    amount_cents: i64,
    /// `manual`, `settlement`, `transfer` or `intercompany`
    #[schema(example = "settlement")]
    origin: &'static str,
    description: String,
    #[schema(required = true)]
    partner_name: Option<String>,
    #[schema(required = true)]
    counterpart_account_name: Option<String>,
    #[schema(required = true)]
    category_name: Option<String>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
}

impl SystemRowData {
    fn of(row: &SystemRow) -> Self {
        Self {
            transaction_id: row.entry.id,
            occurred_on: row.entry.occurred_on,
            amount_cents: row.entry.amount,
            origin: row.entry.origin.as_str(),
            description: row.entry.description.clone(),
            partner_name: row.partner_name.clone(),
            counterpart_account_name: row.entry.counterpart_account_name.clone(),
            category_name: row.entry.category_name.clone(),
            title_id: row.entry.title_id,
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
    /// For `period_close_order`: the month to close first, `yyyy-MM`
    #[schema(required = true)]
    month: Option<String>,
}

impl CanCloseData {
    fn of(check: &Result<(), CloseBlock>) -> Self {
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
    id: Uuid,
    account_id: Uuid,
    #[schema(example = "2026-07")]
    month: String,
    closed_at: DateTime<Utc>,
    #[schema(required = true)]
    closed_by_name: Option<String>,
    system_balance_cents: i64,
    compared_balance_cents: i64,
    /// `ledger`, `typed` or `counted`
    compared_source: String,
    /// True when this close also closed the month
    month_closed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReopenedMonthsData {
    /// `yyyy-MM`, ascending, the month first
    account_months: Vec<String>,
    /// `yyyy-MM`, ascending
    company_months: Vec<String>,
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

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateStatementMatchBody {
    #[schema(min_items = 1, max_items = 50)]
    line_ids: Vec<Uuid>,
    #[schema(min_items = 1, max_items = 50)]
    transaction_ids: Vec<Uuid>,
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
        (status = 503, description = "Two reads of this company already running for 5 s (`timeout`)", body = ErrorBody),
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
    let Some(_permit) = statements.gate.enter(actor.company_id()).await else {
        return busy();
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
        Err(error) => error.into_response(),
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
        (status = 201, description = "The reconciliation after the manual match", body = StatementReconciliationBody),
        (status = 400, description = "A malformed month or body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:reconcile`, `transaction:read` or `account:read`; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company, or no statement for the month (`not_found`)", body = ErrorBody),
        (status = 409, description = "A line or transaction already in a manual match (`already_matched`), or one changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`match_totals_differ`; `invalid` (an empty side, more than 50 ids on a side, n:m, or an id that is not a line of this statement or a live transaction of the account in the month); `period_closed`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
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
            Json(StatementReconciliationBody::of(&response.data)),
        )
            .into_response(),
        Err(error) => error.into_response(),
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
        (status = 200, description = "The reconciliation after the undo; an automatic pair is not proposed again while the statement lasts", body = StatementReconciliationBody),
        (status = 400, description = "A malformed month or id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:reconcile`, `transaction:read` or `account:read`; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account, statement or match (`not_found`)", body = ErrorBody),
        (status = 409, description = "The pair changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`period_closed`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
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
        Ok(response) => Json(StatementReconciliationBody::of(&response.data)).into_response(),
        Err(error) => error.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_third_read_of_a_company_waits_then_gives_up() {
        let gate = ReadGate::default();
        let company_id = Uuid::now_v7();
        let first = gate.enter(company_id).await;
        let second = gate.enter(company_id).await;
        assert!(first.is_some() && second.is_some());
        assert!(gate.enter(company_id).await.is_none());
        assert!(gate.enter(Uuid::now_v7()).await.is_some());
        drop(first);
        assert!(gate.enter(company_id).await.is_some());
    }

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
            for (day, amount) in [(27, -5_200), (3, 900)] {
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
                "partner_name",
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
