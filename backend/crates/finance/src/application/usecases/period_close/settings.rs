use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{month_text, require_owner_user, settings_locked};
use crate::application::repositories::traits::account_repository::{
    AccountRepository, AccountView,
};
use crate::application::repositories::traits::bank_statement_repository::BankStatementRepository;
use crate::application::repositories::traits::period_close_repository::{
    CloseSettingsChange, PeriodCloseRepository, SettingsWrite,
};
use crate::application::usecases::{invalid, rule};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::{format_month, parse_month};
use crate::enterprise::value_objects::statement_mode::StatementMode;

pub struct UpdateCloseSettingsRequest {
    pub account_id: Uuid,
    pub statement_mode: Option<String>,
    pub first_close_month: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseSettingsView {
    pub statement_mode: StatementMode,
    pub first_close_month: Option<NaiveDate>,
    pub last_closed_month: Option<NaiveDate>,
    pub version: i64,
}

#[derive(Debug)]
pub struct UpdateCloseSettingsResponse {
    pub account: AccountView,
    pub first_transaction_on: Option<NaiveDate>,
    pub settings: CloseSettingsView,
}

pub struct UpdateCloseSettingsUseCase {
    statements: Arc<dyn BankStatementRepository>,
    closes: Arc<dyn PeriodCloseRepository>,
    accounts: Arc<dyn AccountRepository>,
}

fn settings_state(
    account_id: Uuid,
    mode: StatementMode,
    first: Option<NaiveDate>,
    version: i64,
) -> serde_json::Value {
    json!({
        "account_id": account_id,
        "statement_mode": mode.as_str(),
        "first_close_month": first.map(month_text),
        "version": version,
    })
}

impl UpdateCloseSettingsUseCase {
    pub fn new(
        statements: Arc<dyn BankStatementRepository>,
        closes: Arc<dyn PeriodCloseRepository>,
        accounts: Arc<dyn AccountRepository>,
    ) -> Self {
        Self {
            statements,
            closes,
            accounts,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCloseSettingsRequest,
    ) -> Result<UpdateCloseSettingsResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let mode = request
            .statement_mode
            .as_deref()
            .map(str::parse::<StatementMode>)
            .transpose()?;
        let first = request
            .first_close_month
            .as_deref()
            .map(|text| parse_month("first_close_month", text))
            .transpose()?;
        let company_id = actor.company_id();
        let found = self
            .statements
            .account(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if mode == Some(StatementMode::WithStatement) && found.account.kind() != AccountKind::Bank {
            return Err(invalid(
                "statement_mode",
                "Só contas bancárias recebem extrato.",
            ));
        }
        let current = self
            .closes
            .close_settings(company_id, request.account_id)
            .await?;
        if current.last_closed_month.is_some() {
            return Err(settings_locked());
        }
        let statement_mode = mode.unwrap_or(found.mode);
        let first_close_month = first.or(current.first_close_month);
        let change = CloseSettingsChange {
            company_id,
            account_id: request.account_id,
            statement_mode,
            first_close_month,
            version: request.version,
            leaves_statement: found.mode == StatementMode::WithStatement
                && statement_mode == StatementMode::WithoutStatement,
            updated_by: user_id,
            updated_at: shared_kernel::now(),
        };
        let action = ActionPerformed::new(
            actor,
            "finance.account_close_settings.update",
            "account_close_settings",
            request.account_id,
        )
        .before(settings_state(
            request.account_id,
            found.mode,
            current.first_close_month,
            current.version,
        ))
        .after(settings_state(
            request.account_id,
            statement_mode,
            first_close_month,
            request.version + 1,
        ));
        match self.closes.save_close_settings(&change, &action).await? {
            SettingsWrite::Saved => {}
            SettingsWrite::Closed => return Err(settings_locked()),
            SettingsWrite::Statement(month) => {
                return Err(rule(
                    "close_settings_locked",
                    &format!("Esta conta tem extrato enviado em {}.", format_month(month)),
                ));
            }
        }
        let account = self
            .accounts
            .view(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let first_transaction_on = self
            .accounts
            .first_transaction_on(company_id, request.account_id)
            .await?;
        Ok(UpdateCloseSettingsResponse {
            account,
            first_transaction_on,
            settings: CloseSettingsView {
                statement_mode,
                first_close_month,
                last_closed_month: None,
                version: request.version + 1,
            },
        })
    }
}
