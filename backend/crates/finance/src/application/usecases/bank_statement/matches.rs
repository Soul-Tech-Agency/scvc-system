use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::reconciliation::{Loaded, ReconciliationReader, ReconciliationView};
use super::{ACCOUNT_READ, RECONCILE, TRANSACTION_READ, period_closed, require_person, written};
use crate::application::repositories::traits::bank_statement_repository::{
    MatchWrite, NewExclusion, NewMatch, Pick, StatementAccount,
};
use crate::application::usecases::{brl, conflict, invalid, rule};
use crate::enterprise::entities::bank_statement::{BankStatement, first_day};

pub const MAX_MATCH_SIDE: usize = 50;
const NOT_IN_MONTH: &str = "Lançamento ou linha não encontrado neste mês.";

pub struct CreateMatchRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub line_ids: Vec<Uuid>,
    pub transaction_ids: Vec<Uuid>,
}

#[derive(Debug)]
pub struct CreateMatchResponse {
    pub data: ReconciliationView,
}

pub struct RemoveMatchRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub match_id: Uuid,
}

#[derive(Debug)]
pub struct RemoveMatchResponse {
    pub data: ReconciliationView,
}

struct Scope {
    user_id: Uuid,
    found: StatementAccount,
    statement: BankStatement,
    loaded: Loaded,
    month: NaiveDate,
}

fn authorize(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = require_person(actor)?;
    actor.require(RECONCILE)?;
    actor.require(TRANSACTION_READ)?;
    actor.require(ACCOUNT_READ)?;
    Ok(user_id)
}

async fn scope(
    reader: &ReconciliationReader,
    actor: &Actor,
    account_id: Uuid,
    month: NaiveDate,
    missing: &'static str,
) -> Result<Scope, UseCaseError> {
    let user_id = authorize(actor)?;
    let month = first_day(month);
    let found = reader
        .statements()
        .account(actor.company_id(), account_id)
        .await?
        .ok_or(UseCaseError::NotFound("account"))?;
    let loaded = reader.load(actor.company_id(), account_id, month).await?;
    let statement = loaded
        .statement
        .clone()
        .ok_or(UseCaseError::NotFound(missing))?;
    if loaded.closed(month) {
        return Err(period_closed(&found.account, &statement));
    }
    Ok(Scope {
        user_id,
        found,
        statement,
        loaded,
        month,
    })
}

fn sorted_unique(ids: &[Uuid]) -> Vec<Uuid> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids.dedup();
    ids
}

fn check_sides(lines: &[Uuid], transactions: &[Uuid]) -> Result<(), UseCaseError> {
    for (field, side) in [("line_ids", lines), ("transaction_ids", transactions)] {
        if side.is_empty() {
            return Err(invalid(
                field,
                "Escolha ao menos uma linha e um lançamento.",
            ));
        }
        if side.len() > MAX_MATCH_SIDE {
            return Err(invalid(
                field,
                "Escolha no máximo 50 linhas ou 50 lançamentos de cada vez.",
            ));
        }
    }
    if lines.len() > 1 && transactions.len() > 1 {
        return Err(invalid(
            "line_ids",
            "Concilie uma linha com vários lançamentos, ou várias linhas com um lançamento.",
        ));
    }
    Ok(())
}

fn line_picks(statement: &BankStatement, ids: &[Uuid]) -> Result<Vec<Pick>, UseCaseError> {
    ids.iter()
        .map(|id| {
            statement
                .lines()
                .iter()
                .find(|line| line.id == *id)
                .map(|line| Pick {
                    id: line.id,
                    amount: line.amount,
                })
                .ok_or_else(|| invalid("line_ids", NOT_IN_MONTH))
        })
        .collect()
}

fn transaction_picks(loaded: &Loaded, ids: &[Uuid]) -> Result<Vec<Pick>, UseCaseError> {
    ids.iter()
        .map(|id| {
            loaded
                .entries
                .iter()
                .find(|entry| entry.id == *id)
                .map(|entry| Pick {
                    id: entry.id,
                    amount: entry.amount,
                })
                .ok_or_else(|| invalid("transaction_ids", NOT_IN_MONTH))
        })
        .collect()
}

fn already_matched() -> UseCaseError {
    conflict(
        "already_matched",
        "Esta linha ou este lançamento já está conciliado.",
    )
}

fn total(picks: &[Pick]) -> i64 {
    picks.iter().map(|pick| pick.amount).sum()
}

fn picked_state(scope: &Scope, lines: &[Pick], transactions: &[Pick]) -> serde_json::Value {
    json!({
        "account_id": scope.found.account.id(),
        "month": scope.month.format("%Y-%m").to_string(),
        "statement_id": scope.statement.id(),
        "line_ids": lines.iter().map(|pick| pick.id).collect::<Vec<_>>(),
        "transaction_ids": transactions.iter().map(|pick| pick.id).collect::<Vec<_>>(),
        "total": total(lines),
    })
}

pub struct CreateMatchUseCase {
    reader: Arc<ReconciliationReader>,
}

impl CreateMatchUseCase {
    pub fn new(reader: Arc<ReconciliationReader>) -> Self {
        Self { reader }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CreateMatchRequest,
    ) -> Result<CreateMatchResponse, UseCaseError> {
        authorize(actor)?;
        let line_ids = sorted_unique(&request.line_ids);
        let transaction_ids = sorted_unique(&request.transaction_ids);
        check_sides(&line_ids, &transaction_ids)?;
        let scope = scope(
            &self.reader,
            actor,
            request.account_id,
            request.month,
            "bank_statement",
        )
        .await?;
        let lines = line_picks(&scope.statement, &line_ids)?;
        let transactions = transaction_picks(&scope.loaded, &transaction_ids)?;
        let taken = scope.loaded.manual.iter().any(|found| {
            found.line_ids.iter().any(|id| line_ids.contains(id))
                || found
                    .transaction_ids
                    .iter()
                    .any(|id| transaction_ids.contains(id))
        });
        if taken {
            return Err(already_matched());
        }
        let (statement_total, system_total) = (total(&lines), total(&transactions));
        if statement_total != system_total {
            return Err(rule(
                "match_totals_differ",
                &format!(
                    "Os valores não batem: extrato {}, sistema {}.",
                    brl(statement_total),
                    brl(system_total)
                ),
            ));
        }
        let new = NewMatch {
            id: Uuid::now_v7(),
            created_by: scope.user_id,
            created_at: shared_kernel::now(),
            lines,
            transactions,
        };
        let action = ActionPerformed::new(
            actor,
            "finance.statement_match.create",
            "statement_match",
            new.id,
        )
        .after(picked_state(&scope, &new.lines, &new.transactions));
        let write = self
            .reader
            .statements()
            .create_match(&scope.statement, &new, &action)
            .await?;
        match written(write, &scope.found.account, &scope.statement)? {
            MatchWrite::Written => {}
            MatchWrite::AlreadyMatched => return Err(already_matched()),
        }
        let data = self
            .reader
            .read(actor.company_id(), &scope.found, scope.month)
            .await?;
        Ok(CreateMatchResponse { data })
    }
}

pub struct RemoveMatchUseCase {
    reader: Arc<ReconciliationReader>,
}

impl RemoveMatchUseCase {
    pub fn new(reader: Arc<ReconciliationReader>) -> Self {
        Self { reader }
    }

    async fn remove_manual(
        &self,
        actor: &Actor,
        scope: &Scope,
        match_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let Some(found) = scope
            .loaded
            .manual
            .iter()
            .find(|found| found.id == match_id)
        else {
            return Ok(false);
        };
        let lines = line_picks(&scope.statement, &found.line_ids).unwrap_or_default();
        let transactions: Vec<Pick> = found
            .transaction_ids
            .iter()
            .map(|id| Pick {
                id: *id,
                amount: scope
                    .loaded
                    .entries
                    .iter()
                    .find(|entry| entry.id == *id)
                    .map(|entry| entry.amount)
                    .unwrap_or_default(),
            })
            .collect();
        let mut before = picked_state(scope, &lines, &transactions);
        before["kind"] = json!("manual");
        let action = ActionPerformed::new(
            actor,
            "finance.statement_match.remove",
            "statement_match",
            found.id,
        )
        .before(before);
        let write = self
            .reader
            .statements()
            .remove_match(&scope.statement, found.id, &action)
            .await?;
        written(write, &scope.found.account, &scope.statement)
    }

    async fn exclude_automatic(
        &self,
        actor: &Actor,
        scope: &Scope,
        line_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let Some(transaction_id) = scope.loaded.reconciliation.automatic_pair(line_id) else {
            return Ok(false);
        };
        let line = line_picks(&scope.statement, &[line_id])?;
        let transaction = transaction_picks(&scope.loaded, &[transaction_id])?;
        let exclusion = NewExclusion {
            line: line[0],
            transaction: transaction[0],
            created_by: scope.user_id,
            created_at: shared_kernel::now(),
        };
        let mut after = picked_state(scope, &line, &transaction);
        after["kind"] = json!("automatic");
        after["excluded"] = json!(true);
        let action = ActionPerformed::new(
            actor,
            "finance.statement_match.remove",
            "statement_match",
            line_id,
        )
        .after(after);
        let write = self
            .reader
            .statements()
            .exclude(&scope.statement, &exclusion, &action)
            .await?;
        written(write, &scope.found.account, &scope.statement)?;
        Ok(true)
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveMatchRequest,
    ) -> Result<RemoveMatchResponse, UseCaseError> {
        let scope = scope(
            &self.reader,
            actor,
            request.account_id,
            request.month,
            "statement_match",
        )
        .await?;
        let removed = self.remove_manual(actor, &scope, request.match_id).await?
            || self
                .exclude_automatic(actor, &scope, request.match_id)
                .await?;
        if !removed {
            return Err(UseCaseError::NotFound("statement_match"));
        }
        let data = self
            .reader
            .read(actor.company_id(), &scope.found, scope.month)
            .await?;
        Ok(RemoveMatchResponse { data })
    }
}
