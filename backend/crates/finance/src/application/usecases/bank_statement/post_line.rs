//! "Lançar" (#177): a line the system misses becomes one lançamento, saved with its match.
use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, Detailed, DetailedStatus, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::matches::{NOT_IN_MONTH, Scope, already_matched, authorize, picked_state, scope};
use super::reconciliation::{ReconciliationReader, ReconciliationView};
use crate::application::ports::planting_directory::PlantingDirectory;
use crate::application::repositories::traits::bank_statement_repository::{
    NewMatch, Pick, StatementAccount, SystemOrigin,
};
use crate::application::repositories::traits::unit_of_work::{
    STATEMENT_LINE_GONE, STATEMENT_LINE_MATCHED,
};
use crate::application::usecases::transaction::register::{RegisterTransactionRequest, prepare};
use crate::application::usecases::{
    Repositories, attempt_of, brl, conflict, period_lock, record_removed,
};
use crate::enterprise::entities::bank_statement::StatementLine;
use crate::enterprise::statement::reconcile::Exclusion;
use crate::enterprise::value_objects::calendar::format_date;
use crate::enterprise::value_objects::cash_direction::CashDirection;

pub struct PostStatementLineRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub line_id: Uuid,
    pub category_id: Uuid,
    pub description: String,
    pub planting_id: Option<Uuid>,
    pub retry: Option<RequestKey>,
}

pub struct PostStatementLineResponse {
    pub data: Option<ReconciliationView>,
    /// An earlier request with the same key saved the lançamento; this one saved nothing.
    pub replayed: bool,
}

pub struct PostStatementLineUseCase {
    repositories: Repositories,
    plantings: Arc<dyn PlantingDirectory>,
    reader: Arc<ReconciliationReader>,
}

impl PostStatementLineUseCase {
    pub fn new(
        repositories: Repositories,
        plantings: Arc<dyn PlantingDirectory>,
        reader: Arc<ReconciliationReader>,
    ) -> Self {
        Self {
            repositories,
            plantings,
            reader,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PostStatementLineRequest,
    ) -> Result<PostStatementLineResponse, UseCaseError> {
        authorize(actor)?;
        actor.require("transaction:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        let (found, replayed) = match outcome {
            Outcome::Saved(found) => (found, false),
            Outcome::Replayed(id) => {
                self.repositories
                    .transactions
                    .entry(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                let found = self
                    .reader
                    .statements()
                    .account(actor.company_id(), request.account_id)
                    .await?
                    .ok_or(UseCaseError::NotFound("account"))?;
                (found, true)
            }
        };
        let data = self
            .reader
            .read_after_write(actor, &found, request.month)
            .await;
        Ok(PostStatementLineResponse { data, replayed })
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &PostStatementLineRequest,
        attempt: Option<&Attempt>,
    ) -> Result<StatementAccount, UseCaseError> {
        let scope = scope(
            &self.reader,
            actor,
            request.account_id,
            request.month,
            "bank_statement",
        )
        .await?;
        let line = scope
            .statement
            .lines()
            .iter()
            .find(|line| line.id == request.line_id)
            .ok_or_else(line_gone)?;
        let matched = scope
            .loaded
            .manual
            .iter()
            .any(|found| found.line_ids.contains(&line.id))
            || scope
                .loaded
                .reconciliation
                .automatic_pair(line.id)
                .is_some();
        if matched {
            return Err(already_matched());
        }
        if already_posted(&scope, line) {
            return Err(line_already_posted(line));
        }

        let direction = if line.amount < 0 {
            CashDirection::Out
        } else {
            CashDirection::In
        };
        let (mut changes, transaction) = prepare(
            &self.repositories,
            self.plantings.as_ref(),
            actor,
            &RegisterTransactionRequest {
                account_id: request.account_id,
                card_id: None,
                installments: None,
                direction: direction.as_str().to_string(),
                amount: line.amount.abs(),
                occurred_on: line.posted_on,
                description: request.description.clone(),
                category_id: request.category_id,
                planting_id: request.planting_id,
                retry: None,
            },
            attempt,
        )
        .await?;
        for after in changes
            .actions
            .iter_mut()
            .filter_map(|action| action.after.as_mut())
        {
            after["statement_line_id"] = json!(line.id);
        }

        let new = NewMatch {
            id: Uuid::now_v7(),
            created_by: scope.user_id,
            created_at: transaction.created_at(),
            lines: vec![Pick {
                id: line.id,
                amount: line.amount,
            }],
            transactions: vec![Pick {
                id: transaction.id(),
                amount: transaction.signed_amount(),
            }],
        };
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.statement_match.create",
                "statement_match",
                new.id,
            )
            .after(picked_state(&scope, &new.lines, &[transaction.id()])),
        );
        changes.statement_match = Some((scope.statement.clone(), new));
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(lost_line)?;
        Ok(scope.found)
    }
}

/// Whether "Desfazer" took off this line a lançamento of its date and value that nothing matches
/// since: another one would repeat the same money.
fn already_posted(scope: &Scope, line: &StatementLine) -> bool {
    scope.loaded.entries.iter().any(|entry| {
        entry.origin == SystemOrigin::Manual
            && entry.occurred_on == line.posted_on
            && entry.amount == line.amount
            && scope.loaded.exclusions.contains(&Exclusion {
                line_id: line.id,
                transaction_id: entry.id,
            })
            && scope
                .loaded
                .reconciliation
                .missing_in_statement
                .contains(&entry.id)
    })
}

fn line_gone() -> UseCaseError {
    Detailed::new(
        DetailedStatus::NotFound,
        "statement_line_gone",
        NOT_IN_MONTH,
    )
    .into()
}

fn line_already_posted(line: &StatementLine) -> UseCaseError {
    conflict(
        "line_already_posted",
        &format!(
            "Já existe um lançamento de {} em {} que foi separado desta linha. Concilie ou estorne esse lançamento antes de lançar de novo.",
            brl(line.amount.abs()),
            format_date(line.posted_on)
        ),
    )
}

/// The same refusals when the line was matched, or its statement replaced, after the check.
fn lost_line(error: UseCaseError) -> UseCaseError {
    match &error {
        UseCaseError::Repository(RepositoryError::Conflict(name))
            if name == STATEMENT_LINE_MATCHED =>
        {
            already_matched()
        }
        UseCaseError::Repository(RepositoryError::Conflict(name))
            if name == STATEMENT_LINE_GONE =>
        {
            line_gone()
        }
        _ => error,
    }
}
