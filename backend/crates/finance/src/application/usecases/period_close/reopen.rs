use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::AccountPeriodReopened;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{month_text, not_closed, removed_account, require_owner_user};
use crate::application::repositories::traits::bank_statement_repository::BankStatementRepository;
use crate::application::repositories::traits::month_close_repository::MonthCloseRepository;
use crate::application::repositories::traits::period_close_repository::{
    AccountReopen, PeriodCloseRepository, ReopenWrite,
};
use crate::enterprise::entities::bank_statement::first_day;
use crate::enterprise::value_objects::reopen_reason::ReopenReason;

const PERSONAL_FIELDS: [&str; 1] = ["/reason"];

pub struct ReopenAccountPeriodRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenedMonths {
    pub account_months: Vec<NaiveDate>,
    pub company_months: Vec<NaiveDate>,
}

#[derive(Debug)]
pub struct ReopenAccountPeriodResponse {
    pub data: ReopenedMonths,
}

pub struct ReopenAccountPeriodUseCase {
    statements: Arc<dyn BankStatementRepository>,
    closes: Arc<dyn PeriodCloseRepository>,
    months: Arc<dyn MonthCloseRepository>,
}

fn months(list: &[NaiveDate]) -> Vec<String> {
    list.iter().copied().map(month_text).collect()
}

impl ReopenAccountPeriodUseCase {
    pub fn new(
        statements: Arc<dyn BankStatementRepository>,
        closes: Arc<dyn PeriodCloseRepository>,
        months: Arc<dyn MonthCloseRepository>,
    ) -> Self {
        Self {
            statements,
            closes,
            months,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenAccountPeriodRequest,
    ) -> Result<ReopenAccountPeriodResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let reason = ReopenReason::parse(&request.reason)?;
        let month = first_day(request.month);
        let company_id = actor.company_id();
        let account_name = match self
            .statements
            .account(company_id, request.account_id)
            .await?
        {
            Some(found) => found.account.name().to_string(),
            None => {
                removed_account(self.months.as_ref(), company_id, request.account_id, month)
                    .await?
                    .ok_or(UseCaseError::NotFound("account"))?
                    .name
            }
        };
        let set = self
            .closes
            .reopen_set(company_id, request.account_id, month)
            .await?;
        let Some(close) = set.account.iter().find(|close| close.month == month) else {
            return Err(not_closed());
        };
        let (account_months, company_months) = (set.account_months(), set.company_months());
        let reopen = AccountReopen {
            company_id,
            account_id: request.account_id,
            month,
            reopened_by: user_id,
            reopened_at: shared_kernel::now(),
            reason,
        };
        let action = ActionPerformed::new(
            actor,
            "finance.account_period.reopen",
            "account_period_close",
            close.id,
        )
        .after(json!({
            "account_id": request.account_id,
            "month": month_text(month),
            "months": months(&account_months),
            "company_months": months(&company_months),
            "reason": reopen.reason.as_str(),
        }))
        .personal_fields(PERSONAL_FIELDS);
        let mut events = vec![EventEnvelope::new(
            actor,
            &AccountPeriodReopened {
                company_id,
                account_id: request.account_id,
                months: account_months.clone(),
                company_months: company_months.clone(),
                reopened_by: user_id,
                reason: reopen.reason.as_str().to_string(),
                occurred_at: reopen.reopened_at,
                account_name: Some(account_name),
            },
        )];
        events.extend(set.company.iter().map(|month_close| {
            ActionPerformed::new(
                actor,
                "finance.month_period.reopen",
                "month_close",
                month_close.id,
            )
            .after(json!({
                "month": month_text(month_close.month),
                "cause": "account_reopen",
                "account_id": request.account_id,
                "reason": reopen.reason.as_str(),
            }))
            .personal_fields(PERSONAL_FIELDS)
            .envelope()
        }));
        match self
            .closes
            .reopen_period(&reopen, &set, &action, &events)
            .await?
        {
            ReopenWrite::Reopened => Ok(ReopenAccountPeriodResponse {
                data: ReopenedMonths {
                    account_months,
                    company_months,
                },
            }),
            ReopenWrite::NotClosed => Err(not_closed()),
        }
    }
}
