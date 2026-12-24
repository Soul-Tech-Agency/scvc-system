use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, CONTENTION, RepositoryError, UseCaseError};

use crate::application::repositories::traits::statement_retention_repository::{
    PurgedStatement, StatementRetentionRepository,
};
use crate::application::usecases::require_system;

pub const PURGE_BATCH: usize = 100;
pub const PURGE_BUDGET: Duration = Duration::from_secs(60);
pub const PURGE_ACTION: &str = "finance.bank_statement.purge";

pub struct PurgeExpiredStatementsRequest {
    pub today: NaiveDate,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatementsPurgeReport {
    pub purged: usize,
    pub more_left: bool,
}

#[derive(Debug)]
pub struct PurgeExpiredStatementsResponse {
    pub data: StatementsPurgeReport,
}

pub struct PurgeExpiredStatementsUseCase {
    statements: Arc<dyn StatementRetentionRepository>,
    budget: Duration,
}

fn purge_action(actor: &Actor, statement: &PurgedStatement) -> ActionPerformed {
    let system = Actor::system(actor.caller().request_id(), statement.company_id);
    ActionPerformed::new(&system, PURGE_ACTION, "bank_statement", statement.id).before(json!({
        "account_id": statement.account_id,
        "month": statement.month.format("%Y-%m").to_string(),
        "sha256": hex::encode(&statement.sha256),
        "line_count": statement.line_count,
        "retain_until": statement.retain_until.to_string(),
    }))
}

impl PurgeExpiredStatementsUseCase {
    pub fn new(statements: Arc<dyn StatementRetentionRepository>, budget: Duration) -> Self {
        Self { statements, budget }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeExpiredStatementsRequest,
    ) -> Result<PurgeExpiredStatementsResponse, UseCaseError> {
        require_system(actor)?;
        let started = Instant::now();
        let action = |statement: &PurgedStatement| purge_action(actor, statement);
        let mut report = StatementsPurgeReport::default();
        loop {
            let purged = match self
                .statements
                .purge_expired(request.today, PURGE_BATCH, &action)
                .await
            {
                Ok(purged) => purged,
                Err(RepositoryError::Conflict(cause)) if cause == CONTENTION => {
                    tracing::warn!(
                        purged = report.purged,
                        "a statements purge batch timed out on a lock; the rest waits for the next run"
                    );
                    report.more_left = true;
                    break;
                }
                Err(error) => {
                    tracing::warn!(
                        purged = report.purged,
                        "a statements purge batch failed; the batches already purged stay purged"
                    );
                    return Err(error.into());
                }
            };
            report.purged += purged.len();
            if purged.len() < PURGE_BATCH {
                report.more_left = false;
                break;
            }
            if started.elapsed() >= self.budget {
                report.more_left = true;
                break;
            }
        }
        tracing::info!(
            purged = report.purged,
            more_left = report.more_left,
            "expired bank statements purged"
        );
        Ok(PurgeExpiredStatementsResponse { data: report })
    }
}

#[cfg(test)]
mod tests;
