use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::application::repositories::traits::bank_statement_repository::{
    BankStatementRepository, CloseRecord, DroppedMatch, LiveMonthClose, MatchWrite, NewExclusion,
    NewMatch, PeriodRecord, Pick, StatementAccount, StatementWrite, SystemEntry,
};
use crate::enterprise::entities::account::BankDetails;
use crate::enterprise::entities::bank_statement::{BankStatement, first_day, last_day};
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::statement::pairing::paired_lines;
use crate::enterprise::statement::reconcile::{Exclusion, ManualMatch};

#[derive(Debug, Clone)]
pub struct FakeMatch {
    pub id: Uuid,
    pub statement_id: Uuid,
    pub line_ids: Vec<Uuid>,
    pub transaction_ids: Vec<Uuid>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct FakeEntry {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub entry: SystemEntry,
}

#[derive(Default)]
pub struct AfterWrite {
    pub written: tokio::sync::Notify,
    pub resume: tokio::sync::Notify,
}

#[derive(Debug, Clone)]
pub struct FakeMonthClose {
    pub id: Uuid,
    pub company_id: Uuid,
    pub month: NaiveDate,
    pub reopened: bool,
    pub closed_by: Uuid,
    pub closed_at: DateTime<Utc>,
    pub cause: MonthCloseCause,
}

impl FakeMonthClose {
    pub fn live(company_id: Uuid, month: NaiveDate) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            month,
            reopened: false,
            closed_by: Uuid::now_v7(),
            closed_at: Utc::now(),
            cause: MonthCloseCause::LastAccount,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FakeReopen {
    pub close_id: Uuid,
    pub cause: &'static str,
    pub reason: String,
    pub by: Uuid,
    pub at: DateTime<Utc>,
}

pub type BeforeWrite = Box<dyn FnOnce(&mut FakeStatementState) + Send>;

#[derive(Default)]
pub struct FakeStatementState {
    pub settings_versions: Vec<(Uuid, i64)>,
    pub month_closes: Vec<FakeMonthClose>,
    pub reopens: Vec<FakeReopen>,
    pub events: Vec<shared_kernel::events::EventEnvelope>,
    pub before_write: Option<BeforeWrite>,
    pub after_write: Option<std::sync::Arc<AfterWrite>>,
    pub accounts: Vec<StatementAccount>,
    pub statements: Vec<(BankStatement, Vec<u8>)>,
    pub closed: Vec<(Uuid, NaiveDate)>,
    pub matches: Vec<FakeMatch>,
    pub entries: Vec<FakeEntry>,
    pub exclusions: Vec<(Uuid, Exclusion)>,
    pub closes: Vec<(Uuid, CloseRecord)>,
    pub first_months: Vec<(Uuid, NaiveDate)>,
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

impl FakeBankStatementRepository {
    async fn paused<T>(&self, result: Result<T, RepositoryError>) -> Result<T, RepositoryError> {
        if let Some(pause) = self.with(|state| state.after_write.clone()) {
            pause.written.notify_one();
            pause.resume.notified().await;
        }
        result
    }
}

impl FakeStatementState {
    fn closed(&self, statement: &BankStatement) -> bool {
        self.closed.iter().any(|(account_id, month)| {
            *account_id == statement.account_id() && *month >= statement.month()
        }) || self.closes.iter().any(|(account_id, close)| {
            *account_id == statement.account_id()
                && close.month >= statement.month()
                && !close.reopened
        })
    }

    fn entry(&self, statement: &BankStatement, pick: &Pick) -> bool {
        let range = statement.month()..=last_day(statement.month());
        self.entries.iter().any(|stored| {
            stored.company_id == statement.company_id()
                && stored.account_id == statement.account_id()
                && stored.entry.id == pick.id
                && stored.entry.amount == pick.amount
                && range.contains(&stored.entry.occurred_on)
        })
    }

    fn line(&self, statement: &BankStatement, pick: &Pick) -> bool {
        self.statements.iter().any(|(stored, _)| {
            stored.company_id() == statement.company_id()
                && stored.id() == statement.id()
                && stored
                    .lines()
                    .iter()
                    .any(|line| line.id == pick.id && line.amount == pick.amount)
        })
    }

    fn matched(&self, lines: &[Pick], transactions: &[Pick]) -> bool {
        self.matches.iter().any(|found| {
            lines.iter().any(|pick| found.line_ids.contains(&pick.id))
                || transactions
                    .iter()
                    .any(|pick| found.transaction_ids.contains(&pick.id))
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

    async fn find_header(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<BankStatement>, RepositoryError> {
        self.find(company_id, account_id, month).await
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

    async fn system_side(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
        limit: usize,
    ) -> Result<Vec<SystemEntry>, RepositoryError> {
        let range = first_day(month)..=last_day(month);
        Ok(self.with(|state| {
            let mut found: Vec<SystemEntry> = state
                .entries
                .iter()
                .filter(|stored| {
                    stored.company_id == company_id
                        && stored.account_id == account_id
                        && range.contains(&stored.entry.occurred_on)
                })
                .map(|stored| stored.entry.clone())
                .collect();
            found.sort_by_key(|entry| (entry.occurred_on, entry.id));
            found.truncate(limit);
            found
        }))
    }

    async fn system_balance(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        as_of: NaiveDate,
    ) -> Result<i64, RepositoryError> {
        Ok(self.with(|state| {
            let opening = state
                .accounts
                .iter()
                .find(|candidate| {
                    candidate.account.company_id() == company_id
                        && candidate.account.id() == account_id
                })
                .map(|candidate| candidate.account.opening_balance())
                .unwrap_or_default();
            opening
                + state
                    .entries
                    .iter()
                    .filter(|stored| {
                        stored.company_id == company_id
                            && stored.account_id == account_id
                            && stored.entry.occurred_on <= as_of
                    })
                    .map(|stored| stored.entry.amount)
                    .sum::<i64>()
        }))
    }

    async fn manual_matches(
        &self,
        _company_id: Uuid,
        statement_id: Uuid,
    ) -> Result<Vec<ManualMatch>, RepositoryError> {
        Ok(self.with(|state| {
            state
                .matches
                .iter()
                .filter(|found| found.statement_id == statement_id)
                .map(|found| ManualMatch {
                    id: found.id,
                    line_ids: found.line_ids.clone(),
                    transaction_ids: found.transaction_ids.clone(),
                    created_by: found.created_by,
                    created_at: found.created_at,
                })
                .collect()
        }))
    }

    async fn exclusions(
        &self,
        _company_id: Uuid,
        statement_id: Uuid,
    ) -> Result<Vec<Exclusion>, RepositoryError> {
        Ok(self.with(|state| {
            state
                .exclusions
                .iter()
                .filter(|(statement, _)| *statement == statement_id)
                .map(|(_, exclusion)| *exclusion)
                .collect()
        }))
    }

    async fn period_record(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<PeriodRecord, RepositoryError> {
        let from = month
            .checked_sub_months(chrono::Months::new(1))
            .unwrap_or(month);
        Ok(self.with(|state| {
            let mut closes: Vec<CloseRecord> = state
                .closes
                .iter()
                .filter(|(account, close)| *account == account_id && close.month >= from)
                .map(|(_, close)| close.clone())
                .collect();
            closes.sort_by_key(|close| (close.month, close.closed_at, close.id));
            PeriodRecord {
                first_close_month: state
                    .first_months
                    .iter()
                    .find(|(account, _)| *account == account_id)
                    .map(|(_, first)| *first),
                last_live_close: state
                    .closes
                    .iter()
                    .filter(|(account, close)| *account == account_id && !close.reopened)
                    .map(|(_, close)| close.month)
                    .max(),
                closes,
                month_closes: state
                    .month_closes
                    .iter()
                    .filter(|close| {
                        close.company_id == company_id && !close.reopened && close.month >= month
                    })
                    .map(|close| LiveMonthClose {
                        month: close.month,
                        cause: close.cause,
                        closed_at: close.closed_at,
                    })
                    .collect(),
            }
        }))
    }

    async fn create_match(
        &self,
        statement: &BankStatement,
        new: &NewMatch,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<MatchWrite>, RepositoryError> {
        let result = self.with(|state| {
            if state.closed(statement) {
                return Ok(StatementWrite::PeriodClosed);
            }
            if state.matched(&new.lines, &new.transactions) {
                return Ok(StatementWrite::Done(MatchWrite::AlreadyMatched));
            }
            if !new.lines.iter().all(|pick| state.line(statement, pick))
                || !new
                    .transactions
                    .iter()
                    .all(|pick| state.entry(statement, pick))
            {
                return Err(RepositoryError::Conflict("statement_matches".to_string()));
            }
            state.matches.push(FakeMatch {
                id: new.id,
                statement_id: statement.id(),
                line_ids: new.lines.iter().map(|pick| pick.id).collect(),
                transaction_ids: new.transactions.iter().map(|pick| pick.id).collect(),
                created_by: new.created_by,
                created_at: new.created_at,
            });
            state.actions.push(action.clone());
            state.writes += 1;
            Ok(StatementWrite::Done(MatchWrite::Written))
        });
        self.paused(result).await
    }

    async fn remove_match(
        &self,
        statement: &BankStatement,
        match_id: Uuid,
        _by: Uuid,
        _at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<bool>, RepositoryError> {
        let result = self.with(|state| {
            if state.closed(statement) {
                return Ok(StatementWrite::PeriodClosed);
            }
            let Some(index) = state
                .matches
                .iter()
                .position(|found| found.id == match_id && found.statement_id == statement.id())
            else {
                return Ok(StatementWrite::Done(false));
            };
            let undone = state.matches.remove(index);
            for line_id in undone.line_ids {
                for transaction_id in &undone.transaction_ids {
                    let pair = (
                        statement.id(),
                        Exclusion {
                            line_id,
                            transaction_id: *transaction_id,
                        },
                    );
                    if !state.exclusions.contains(&pair) {
                        state.exclusions.push(pair);
                    }
                }
            }
            state.actions.push(action.clone());
            state.writes += 1;
            Ok(StatementWrite::Done(true))
        });
        self.paused(result).await
    }

    async fn exclude(
        &self,
        statement: &BankStatement,
        exclusion: &NewExclusion,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<MatchWrite>, RepositoryError> {
        let result = self.with(|state| {
            if state.closed(statement) {
                return Ok(StatementWrite::PeriodClosed);
            }
            if !state.line(statement, &exclusion.line)
                || !state.entry(statement, &exclusion.transaction)
            {
                return Err(RepositoryError::Conflict(
                    "statement_auto_exclusions".to_string(),
                ));
            }
            let pair = Exclusion {
                line_id: exclusion.line.id,
                transaction_id: exclusion.transaction.id,
            };
            if state.exclusions.iter().any(|(_, stored)| *stored == pair) {
                return Ok(StatementWrite::Done(MatchWrite::AlreadyMatched));
            }
            state.exclusions.push((statement.id(), pair));
            state.actions.push(action.clone());
            state.writes += 1;
            Ok(StatementWrite::Done(MatchWrite::Written))
        });
        self.paused(result).await
    }
}
