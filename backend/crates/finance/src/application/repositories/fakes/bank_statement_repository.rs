use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::application::repositories::traits::bank_statement_repository::{
    BankStatementRepository, DroppedMatch, StatementAccount, StatementWrite,
};
use crate::enterprise::entities::account::BankDetails;
use crate::enterprise::entities::bank_statement::BankStatement;
use crate::enterprise::statement::pairing::paired_lines;

#[derive(Debug, Clone)]
pub struct FakeMatch {
    pub id: Uuid,
    pub statement_id: Uuid,
    pub line_ids: Vec<Uuid>,
}

#[derive(Default)]
pub struct FakeStatementState {
    pub accounts: Vec<StatementAccount>,
    pub statements: Vec<(BankStatement, Vec<u8>)>,
    pub closed: Vec<(Uuid, NaiveDate)>,
    pub matches: Vec<FakeMatch>,
    pub actions: Vec<ActionPerformed>,
    pub writes: usize,
    pub concurrent: Option<(BankStatement, Vec<u8>)>,
}

#[derive(Default)]
pub struct FakeBankStatementRepository {
    pub state: Mutex<FakeStatementState>,
}

impl FakeBankStatementRepository {
    pub fn with<R>(&self, change: impl FnOnce(&mut FakeStatementState) -> R) -> R {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        change(&mut state)
    }
}

impl FakeStatementState {
    fn closed(&self, statement: &BankStatement) -> bool {
        self.closed.iter().any(|(account_id, month)| {
            *account_id == statement.account_id() && *month >= statement.month()
        })
    }

    fn position(&self, statement: &BankStatement) -> Option<usize> {
        self.statements.iter().position(|(stored, _)| {
            stored.company_id() == statement.company_id() && stored.id() == statement.id()
        })
    }
}

#[async_trait]
impl BankStatementRepository for FakeBankStatementRepository {
    async fn account(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<StatementAccount>, RepositoryError> {
        Ok(self.with(|state| {
            state
                .accounts
                .iter()
                .find(|candidate| {
                    candidate.account.company_id() == company_id
                        && candidate.account.id() == account_id
                        && !candidate.account.is_removed()
                })
                .cloned()
        }))
    }

    async fn bank_accounts(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, BankDetails)>, RepositoryError> {
        Ok(self.with(|state| {
            state
                .accounts
                .iter()
                .filter(|candidate| {
                    candidate.account.company_id() == company_id && !candidate.account.is_removed()
                })
                .filter_map(|candidate| {
                    candidate
                        .account
                        .bank()
                        .map(|bank| (candidate.account.id(), bank.clone()))
                })
                .collect()
        }))
    }

    async fn find(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<BankStatement>, RepositoryError> {
        Ok(self.with(|state| {
            state
                .statements
                .iter()
                .map(|(statement, _)| statement)
                .find(|statement| {
                    statement.company_id() == company_id
                        && statement.account_id() == account_id
                        && statement.month() == month
                })
                .cloned()
        }))
    }

    async fn create(
        &self,
        statement: &BankStatement,
        content: &[u8],
        action: &ActionPerformed,
    ) -> Result<StatementWrite<()>, RepositoryError> {
        self.with(|state| {
            if let Some(concurrent) = state.concurrent.take() {
                state.statements.push(concurrent);
            }
            if state.closed(statement) {
                return Ok(StatementWrite::PeriodClosed);
            }
            let taken = state.statements.iter().any(|(stored, _)| {
                stored.account_id() == statement.account_id() && stored.month() == statement.month()
            });
            if taken {
                return Err(RepositoryError::Conflict(
                    "bank_statements_account_month_key".to_string(),
                ));
            }
            state.statements.push((statement.clone(), content.to_vec()));
            state.actions.push(action.clone());
            state.writes += 1;
            Ok(StatementWrite::Done(()))
        })
    }

    async fn replace(
        &self,
        statement: &BankStatement,
        content: &[u8],
        action: &ActionPerformed,
    ) -> Result<StatementWrite<Vec<DroppedMatch>>, RepositoryError> {
        self.with(|state| {
            if state.closed(statement) {
                return Ok(StatementWrite::PeriodClosed);
            }
            let Some(at) = state.position(statement) else {
                return Err(RepositoryError::Conflict("bank_statements".to_string()));
            };
            let current = state.statements[at].0.clone();
            if current.version() != statement.version() {
                return Err(RepositoryError::Conflict("bank_statements".to_string()));
            }
            let paired = paired_lines(current.lines(), statement.lines());
            let mut dropped = Vec::new();
            for found in state
                .matches
                .iter_mut()
                .filter(|found| found.statement_id == statement.id())
            {
                if found.line_ids.iter().all(|id| paired.contains_key(id)) {
                    found.line_ids = found.line_ids.iter().map(|id| paired[id]).collect();
                    continue;
                }
                let lines: Vec<_> = current
                    .lines()
                    .iter()
                    .filter(|line| found.line_ids.contains(&line.id))
                    .collect();
                dropped.push(DroppedMatch {
                    match_id: found.id,
                    posted_on: lines
                        .iter()
                        .map(|line| line.posted_on)
                        .min()
                        .unwrap_or_default(),
                    total: lines.iter().map(|line| line.amount).sum(),
                    line_count: lines.len(),
                });
            }
            let dropped_ids: Vec<Uuid> = dropped.iter().map(|found| found.match_id).collect();
            state
                .matches
                .retain(|found| !dropped_ids.contains(&found.id));
            state.statements[at] = (statement.clone().next_version(), content.to_vec());
            state.actions.push(action.clone());
            state.writes += 1;
            dropped.sort_by_key(|found| (found.posted_on, found.match_id));
            Ok(StatementWrite::Done(dropped))
        })
    }

    async fn save_balance(
        &self,
        statement: &BankStatement,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<()>, RepositoryError> {
        self.with(|state| {
            if state.closed(statement) {
                return Ok(StatementWrite::PeriodClosed);
            }
            let Some(at) = state.position(statement) else {
                return Err(RepositoryError::Conflict("bank_statements".to_string()));
            };
            if state.statements[at].0.version() != statement.version() {
                return Err(RepositoryError::Conflict("bank_statements".to_string()));
            }
            state.statements[at].0 = statement.clone().next_version();
            state.actions.push(action.clone());
            state.writes += 1;
            Ok(StatementWrite::Done(()))
        })
    }
}
