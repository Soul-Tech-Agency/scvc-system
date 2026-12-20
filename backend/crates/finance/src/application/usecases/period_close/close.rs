use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::AccountPeriodClosed;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{already_closed, month_text, refusal, require_owner_user};
use crate::application::repositories::traits::bank_statement_repository::CloseRecord;
use crate::application::repositories::traits::period_close_repository::{
    CloseSnapshot, CloseWrite, NewAccountClose, PeriodCloseRepository, StatementStamp,
};
use crate::application::usecases::bank_statement::reconciliation::{
    Loaded, ReconciliationReader, not_ended,
};
use crate::application::usecases::{brl, invalid, rule};
use crate::enterprise::entities::bank_statement::{first_day, last_day};
use crate::enterprise::statement::close_check::{CloseBlock, ComparedSource};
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
        let month = first_day(request.month);
        let counted = request
            .counted_balance_cents
            .map(|cents| capped_money("counted_balance_cents", cents))
            .transpose()?;
        let company_id = actor.company_id();
        let statements = self.reader.statements();
        let found = statements
            .account(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if found.mode == StatementMode::WithStatement && counted.is_some() {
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
            .facts(found.mode, month, system)
            .check()
            .map_err(|block| refusal(block, month))?;
        let (compared_balance, compared_source) = match found.mode {
            StatementMode::WithStatement => loaded
                .statement
                .as_ref()
                .and_then(|statement| statement.compared_balance())
                .map(|(amount, source)| (amount, ComparedSource::from(source)))
                .ok_or_else(|| refusal(CloseBlock::StatementBalanceMissing, month))?,
            StatementMode::WithoutStatement => {
                let counted = counted
                    .ok_or_else(|| invalid("counted_balance_cents", "Informe o saldo contado."))?;
                if counted != system {
                    return Err(rule(
                        "counted_balance_differs",
                        &format!(
                            "O saldo contado ({}) difere do saldo do sistema ({}). Acerte os lançamentos antes de fechar.",
                            brl(counted),
                            brl(system)
                        ),
                    ));
                }
                (counted, ComparedSource::Counted)
            }
        };
        let statement = loaded
            .statement
            .as_ref()
            .filter(|_| found.mode == StatementMode::WithStatement);
        let close = NewAccountClose {
            id: Uuid::now_v7(),
            company_id,
            account_id: request.account_id,
            month,
            closed_by: user_id,
            closed_at: shared_kernel::now(),
            system_balance: system,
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
        let expected = snapshot(found.mode, month, &loaded, system);
        match self
            .closes
            .close_period(&close, &expected, &action, &[event])
            .await?
        {
            CloseWrite::Closed => {}
            CloseWrite::AlreadyClosed => return Err(already_closed(month)),
        }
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
                month_closed: false,
            },
        })
    }
}
