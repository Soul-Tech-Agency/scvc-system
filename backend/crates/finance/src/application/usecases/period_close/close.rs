use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::AccountPeriodClosed;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::months::checked_month;
use super::{
    already_closed, bill_differs, counted_differs, month_text, refusal, require_owner_user,
};
use crate::application::repositories::traits::bank_statement_repository::CloseRecord;
use crate::application::repositories::traits::period_close_repository::{
    CloseSnapshot, CloseWrite, MonthCloseIntent, NewAccountClose, PeriodCloseRepository,
    StatementStamp,
};
use crate::application::usecases::bank_statement::reconciliation::{
    Loaded, ReconciliationReader, not_ended,
};
use crate::application::usecases::invalid;
use crate::enterprise::entities::bank_statement::{first_day, last_day};
use crate::enterprise::statement::close_check::{CloseBlock, ComparedSource};
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::statement_mode::StatementMode;

pub struct CloseAccountPeriodRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub counted_balance_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountPeriodCloseView {
    pub account_id: Uuid,
    pub record: CloseRecord,
    pub closed_by_name: Option<String>,
    pub month_closed: bool,
}

#[derive(Debug)]
pub struct CloseAccountPeriodResponse {
    pub data: AccountPeriodCloseView,
}

pub struct CloseAccountPeriodUseCase {
    reader: Arc<ReconciliationReader>,
    closes: Arc<dyn PeriodCloseRepository>,
}

fn snapshot(
    mode: StatementMode,
    month: NaiveDate,
    loaded: &Loaded,
    system_balance: i64,
) -> CloseSnapshot {
    CloseSnapshot {
        statement_mode: mode,
        first_close_month: loaded.period.first_close_month,
        previous_closed: loaded.previous_closed(month),
        statement: loaded.statement.as_ref().map(|statement| StatementStamp {
            id: statement.id(),
            version: statement.version(),
            sha256: *statement.sha256(),
        }),
        entries: loaded
            .entries
            .iter()
            .map(|entry| (entry.id, entry.occurred_on, entry.amount))
            .collect(),
        manual_matches: loaded.manual.iter().map(|found| found.id).collect(),
        exclusions: loaded.exclusions.clone(),
        system_balance,
    }
    .sorted()
}

impl CloseAccountPeriodUseCase {
    pub fn new(reader: Arc<ReconciliationReader>, closes: Arc<dyn PeriodCloseRepository>) -> Self {
        Self { reader, closes }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseAccountPeriodRequest,
    ) -> Result<CloseAccountPeriodResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let month = checked_month(request.month)?;
        let counted = request
            .counted_balance_cents
            .map(|cents| capped_money("counted_balance_cents", cents))
            .transpose()?;
        let company_id = actor.company_id();
        let statements = self.reader.statements();
        let mode = statements
            .account(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?
            .mode;
        if mode == StatementMode::WithStatement && counted.is_some() {
            return Err(invalid(
                "counted_balance_cents",
                "O saldo contado só vale para contas sem extrato.",
            ));
        }
        if month >= first_day(today()) {
            return Err(not_ended(month));
        }
        let loaded = self
            .reader
            .load(company_id, request.account_id, month)
            .await?;
        let system = statements
            .system_balance(company_id, request.account_id, last_day(month))
            .await?;
        loaded
            .facts(mode, month, system)
            .check()
            .map_err(|block| refusal(block, month))?;
        let printed = self
            .closes
            .bill_figure(company_id, request.account_id, month)
            .await?;
        let (compared_balance, compared_source) = match mode {
            StatementMode::WithStatement => loaded
                .statement
                .as_ref()
                .and_then(|statement| statement.compared_balance())
                .map(|(amount, source)| (amount, ComparedSource::from(source)))
                .ok_or_else(|| refusal(CloseBlock::StatementBalanceMissing, month))?,
            StatementMode::WithoutStatement => {
                let counted = counted.ok_or_else(|| {
                    invalid(
                        "counted_balance_cents",
                        match printed {
                            Some(_) => "Informe o total da fatura.",
                            None => "Informe o saldo contado.",
                        },
                    )
                })?;
                match printed {
                    Some(printed) if counted != printed => {
                        return Err(bill_differs(counted, printed));
                    }
                    Some(_) => (counted, ComparedSource::Bill),
                    None if counted != system => return Err(counted_differs(counted, system)),
                    None => (counted, ComparedSource::Counted),
                }
            }
        };
        let statement = loaded
            .statement
            .as_ref()
            .filter(|_| mode == StatementMode::WithStatement);
        let close = NewAccountClose {
            id: Uuid::now_v7(),
            company_id,
            account_id: request.account_id,
            month,
            closed_by: user_id,
            closed_at: shared_kernel::now(),
            system_balance: printed.unwrap_or(system),
            compared_balance,
            compared_source,
            statement_id: statement.map(|statement| statement.id()),
            statement_sha256: statement.map(|statement| *statement.sha256()),
            matched_lines: statement
                .map(|_| loaded.reconciliation.matched_total.count)
                .unwrap_or_default(),
        };
        let action = ActionPerformed::new(
            actor,
            "finance.account_period.close",
            "account_period_close",
            close.id,
        )
        .after(json!({
            "account_id": close.account_id,
            "month": month_text(month),
            "system_balance": close.system_balance,
            "compared_balance": close.compared_balance,
            "compared_source": close.compared_source.as_str(),
            "statement_id": close.statement_id,
            "matched_lines": close.matched_lines,
        }));
        let event = EventEnvelope::new(
            actor,
            &AccountPeriodClosed {
                company_id,
                account_id: close.account_id,
                month,
                close_id: close.id,
                occurred_at: close.closed_at,
            },
        );
        let expected = snapshot(mode, month, &loaded, system);
        let month_close_id = Uuid::now_v7();
        let intent = MonthCloseIntent {
            id: month_close_id,
            action: ActionPerformed::new(
                actor,
                "finance.month_period.close",
                "month_close",
                month_close_id,
            )
            .after(json!({
                "month": month_text(month),
                "cause": MonthCloseCause::LastAccount.as_str(),
                "account_id": close.account_id,
            })),
            events: Vec::new(),
        };
        let month_closed = match self
            .closes
            .close_period(&close, &expected, &intent, &action, &[event])
            .await?
        {
            CloseWrite::Closed => false,
            CloseWrite::ClosedWithMonth => true,
            CloseWrite::AlreadyClosed => return Err(already_closed(month)),
        };
        let closed_by_name = match self.reader.members().names(company_id, &[user_id]).await {
            Ok(names) => names.get(&user_id).cloned(),
            Err(error) => {
                tracing::warn!(error = %error, "the closer's name could not be read after the close");
                None
            }
        };
        Ok(CloseAccountPeriodResponse {
            data: AccountPeriodCloseView {
                account_id: close.account_id,
                record: CloseRecord {
                    id: close.id,
                    month,
                    closed_by: user_id,
                    closed_at: close.closed_at,
                    system_balance: close.system_balance,
                    compared_balance: close.compared_balance,
                    compared_source: close.compared_source.as_str().to_string(),
                    reopened: false,
                },
                closed_by_name,
                month_closed,
            },
        })
    }
}
