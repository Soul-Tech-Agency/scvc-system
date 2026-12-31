use std::sync::Arc;

use bytes::Bytes;
use chrono::NaiveDate;
use serde_json::json;
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::reconciliation::{ReconciliationReader, ReconciliationView, sees_reconciliation};
use super::{UPLOAD, require_person, written};
use crate::application::repositories::traits::bank_statement_repository::{
    DroppedMatch, StatementAccount,
};
use crate::application::usecases::period_close::incomplete_period;
use crate::application::usecases::rule;
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::bank_statement::{BankStatement, StatementUpload, first_day};
use crate::enterprise::statement::identity::{Identity, same_account};
use crate::enterprise::statement::ofx::{MAX_FILE_BYTES, OfxStatement, Unreadable, parse};
use crate::enterprise::value_objects::calendar::{format_month, today};
use crate::enterprise::value_objects::statement_mode::StatementMode;

pub struct UploadPermit {
    account_id: Uuid,
    month: NaiveDate,
    uploaded_by: Uuid,
}

pub struct UploadStatementRequest {
    pub permit: UploadPermit,
    pub content: Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedStatement {
    pub statement: BankStatement,
    pub replaced: bool,
    pub lines_read: usize,
    pub auto_matched: usize,
    pub duplicates: usize,
    pub dropped_matches: Vec<DroppedMatch>,
    pub reconciliation: Option<ReconciliationView>,
}

#[derive(Debug)]
pub struct UploadStatementResponse {
    pub data: UploadedStatement,
    pub created: bool,
}

pub struct UploadStatementUseCase {
    reader: Arc<ReconciliationReader>,
}

fn unreadable(reason: Unreadable) -> UseCaseError {
    rule("statement_invalid", &reason.message())
}

fn parser_stopped(_: tokio::task::JoinError) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(
        "the statement parser stopped".into(),
    ))
}

fn replay(current: &BankStatement, duplicates: usize) -> UploadStatementResponse {
    UploadStatementResponse {
        data: UploadedStatement {
            statement: current.clone(),
            replaced: false,
            lines_read: current.lines().len(),
            auto_matched: 0,
            duplicates,
            dropped_matches: Vec::new(),
            reconciliation: None,
        },
        created: false,
    }
}

fn wrong_account(actor: &Actor, account: &Account) -> UseCaseError {
    let message = match account.bank() {
        Some(bank) if actor.has("account:read") => format!(
            "O extrato é de outra conta (banco {}, agência {}, conta {}).",
            bank.bank_code(),
            bank.branch(),
            bank.number()
        ),
        _ => "O extrato é de outra conta.".to_string(),
    };
    rule("statement_wrong_account", &message)
}

fn audit(
    actor: &Actor,
    statement: &BankStatement,
    replaced: Option<&BankStatement>,
) -> ActionPerformed {
    let state = |statement: &BankStatement| {
        json!({
            "account_id": statement.account_id(),
            "month": statement.month().format("%Y-%m").to_string(),
            "sha256": hex::encode(statement.sha256()),
            "line_count": statement.lines().len(),
        })
    };
    let action = if replaced.is_some() {
        "finance.bank_statement.replace"
    } else {
        "finance.bank_statement.upload"
    };
    let mut after = state(statement);
    after["replaced"] = json!(replaced.is_some());
    let performed =
        ActionPerformed::new(actor, action, "bank_statement", statement.id()).after(after);
    match replaced {
        Some(current) => performed.before(state(current)),
        None => performed,
    }
}

impl UploadStatementUseCase {
    pub fn new(reader: Arc<ReconciliationReader>) -> Self {
        Self { reader }
    }

    async fn summarized(
        &self,
        actor: &Actor,
        found: &StatementAccount,
        mut response: UploadStatementResponse,
    ) -> UploadStatementResponse {
        let view = self
            .reader
            .read_after_write(actor.company_id(), found, response.data.statement.month())
            .await;
        response.data.auto_matched = view.as_ref().map_or(0, |view| view.automatic_matches);
        response.data.reconciliation = view.filter(|_| sees_reconciliation(actor));
        response
    }

    pub fn authorize(
        &self,
        actor: &Actor,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<UploadPermit, UseCaseError> {
        let uploaded_by = require_person(actor)?;
        actor.require(UPLOAD)?;
        Ok(UploadPermit {
            account_id,
            month: first_day(month),
            uploaded_by,
        })
    }

    async fn statement_account(
        &self,
        actor: &Actor,
        permit: &UploadPermit,
    ) -> Result<StatementAccount, UseCaseError> {
        if permit.month >= first_day(today()) {
            return Err(rule(
                "period_not_ended",
                &format!("O mês {} ainda não terminou.", format_month(permit.month)),
            ));
        }
        let found = self
            .reader
            .statements()
            .account(actor.company_id(), permit.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if found.mode != StatementMode::WithStatement || found.account.bank().is_none() {
            return Err(super::statement_not_expected());
        }
        Ok(found)
    }

    async fn read(content: &Bytes) -> Result<OfxStatement, UseCaseError> {
        if content.len() > MAX_FILE_BYTES {
            return Err(unreadable(Unreadable::TooLarge));
        }
        let bytes = content.clone();
        tokio::task::spawn_blocking(move || parse(&bytes))
            .await
            .map_err(parser_stopped)?
            .map_err(unreadable)
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UploadStatementRequest,
    ) -> Result<UploadStatementResponse, UseCaseError> {
        let UploadStatementRequest { permit, content } = request;
        let found = self.statement_account(actor, &permit).await?;
        let account = &found.account;
        let ofx = Self::read(&content).await?;
        let accounts = self
            .reader
            .statements()
            .bank_accounts(actor.company_id())
            .await?;
        match same_account(&ofx.account, account.id(), &accounts).map_err(unreadable)? {
            Identity::Matches => {}
            Identity::WrongAccount => return Err(wrong_account(actor, account)),
        }
        let sha256: [u8; 32] = Sha256::digest(&content).into();
        let duplicates = ofx.duplicates;
        let current = self
            .reader
            .statements()
            .find(actor.company_id(), account.id(), permit.month)
            .await?;
        if let Some(current) = current
            .as_ref()
            .filter(|current| *current.sha256() == sha256)
        {
            return Ok(self
                .summarized(actor, &found, replay(current, duplicates))
                .await);
        }
        let fresh = BankStatement::read(
            StatementUpload {
                company_id: actor.company_id(),
                account_id: account.id(),
                month: permit.month,
                sha256,
                size_bytes: content.len(),
                uploaded_by: permit.uploaded_by,
                uploaded_at: shared_kernel::now(),
            },
            ofx,
        )
        .map_err(|error| incomplete_period(error, permit.month))?;
        let (statement, dropped_matches, replaced) = match current {
            None => {
                let action = audit(actor, &fresh, None);
                let write = match self
                    .reader
                    .statements()
                    .create(&fresh, &content, &action)
                    .await
                {
                    Err(RepositoryError::Conflict(constraint)) => {
                        let raced = self
                            .reader
                            .statements()
                            .find(actor.company_id(), account.id(), permit.month)
                            .await?;
                        if let Some(raced) = raced.filter(|raced| *raced.sha256() == sha256) {
                            return Ok(self
                                .summarized(actor, &found, replay(&raced, duplicates))
                                .await);
                        }
                        return Err(RepositoryError::Conflict(constraint).into());
                    }
                    other => other?,
                };
                written(write, account, &fresh)?;
                (fresh, Vec::new(), false)
            }
            Some(current) => {
                let fresh = fresh.replacing(&current);
                let action = audit(actor, &fresh, Some(&current));
                let write = self
                    .reader
                    .statements()
                    .replace(&fresh, &content, &action)
                    .await?;
                let dropped = written(write, account, &fresh)?;
                (fresh.next_version(), dropped, true)
            }
        };
        let response = UploadStatementResponse {
            data: UploadedStatement {
                lines_read: statement.lines().len(),
                statement,
                replaced,
                auto_matched: 0,
                duplicates,
                dropped_matches,
                reconciliation: None,
            },
            created: !replaced,
        };
        Ok(self.summarized(actor, &found, response).await)
    }
}

#[cfg(test)]
pub(crate) mod tests;
