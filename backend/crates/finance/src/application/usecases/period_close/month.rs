use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::months::{MonthDetail, MonthReader};
use super::{month_text, require_owner_user};
use crate::application::repositories::traits::month_close_repository::{
    MonthCloseRepository, MonthCloseWrite, MonthReopen, MonthReopenWrite, NewMonthClose,
};
use crate::application::usecases::bank_statement::reconciliation::{
    ReconciliationReader, not_ended,
};
use crate::application::usecases::conflict;
use crate::enterprise::entities::bank_statement::{first_day, last_day};
use crate::enterprise::value_objects::calendar::{format_month, today};
use crate::enterprise::value_objects::reopen_reason::ReopenReason;

const PERSONAL_FIELDS: [&str; 1] = ["/reason"];

pub(crate) fn month_already_closed(month: NaiveDate) -> UseCaseError {
    conflict(
        "period_already_closed",
        &format!("O mês {} já estava fechado.", format_month(month)),
    )
}

pub(crate) fn month_not_closed() -> UseCaseError {
    conflict("period_not_closed", "Esse mês já tinha sido reaberto.")
}

pub(crate) fn accounts_open(open: &[(Uuid, String)]) -> UseCaseError {
    let names: Vec<&str> = open.iter().map(|(_, name)| name.as_str()).collect();
    UseCaseError::CloseRefused {
        code: "month_accounts_open",
        message: format!("Ainda há contas abertas neste mês: {}.", names.join(", ")),
        month: None,
        differences: None,
        difference_cents: None,
    }
}

pub struct CloseMonthRequest {
    pub month: NaiveDate,
}

#[derive(Debug)]
pub struct CloseMonthResponse {
    pub data: MonthDetail,
}

pub struct CloseMonthUseCase {
    reader: Arc<ReconciliationReader>,
    months: Arc<dyn MonthCloseRepository>,
}

impl CloseMonthUseCase {
    pub fn new(reader: Arc<ReconciliationReader>, months: Arc<dyn MonthCloseRepository>) -> Self {
        Self { reader, months }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseMonthRequest,
    ) -> Result<CloseMonthResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let month = first_day(request.month);
        if month >= first_day(today()) {
            return Err(not_ended(month));
        }
        let close = NewMonthClose {
            id: Uuid::now_v7(),
            company_id: actor.company_id(),
            month,
            closed_by: user_id,
            closed_at: shared_kernel::now(),
        };
        let action =
            ActionPerformed::new(actor, "finance.month_period.close", "month_close", close.id)
                .after(json!({
                    "month": month_text(month),
                    "cause": "manual",
                }));
        match self.months.close_month(&close, &action, &[]).await? {
            MonthCloseWrite::Closed => {}
            MonthCloseWrite::AlreadyClosed => return Err(month_already_closed(month)),
            MonthCloseWrite::OpenAccounts(open) => return Err(accounts_open(&open)),
        }
        let data = MonthReader::new(self.reader.clone(), self.months.clone())
            .detail(actor, month)
            .await?;
        Ok(CloseMonthResponse { data })
    }
}

pub struct ReopenMonthRequest {
    pub month: NaiveDate,
    pub reason: String,
}

#[derive(Debug)]
pub struct ReopenMonthResponse {
    pub data: MonthDetail,
}

pub struct ReopenMonthUseCase {
    reader: Arc<ReconciliationReader>,
    months: Arc<dyn MonthCloseRepository>,
}

impl ReopenMonthUseCase {
    pub fn new(reader: Arc<ReconciliationReader>, months: Arc<dyn MonthCloseRepository>) -> Self {
        Self { reader, months }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenMonthRequest,
    ) -> Result<ReopenMonthResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let reason = ReopenReason::parse(&request.reason)?;
        let month = first_day(request.month);
        let company_id = actor.company_id();
        let record = self
            .months
            .record(company_id, month, last_day(month))
            .await?;
        let Some(live) = record
            .month_closes
            .iter()
            .find(|close| close.month == month && close.reopen.is_none())
        else {
            return Err(month_not_closed());
        };
        let reopen = MonthReopen {
            id: live.id,
            company_id,
            month,
            reopened_by: user_id,
            reopened_at: shared_kernel::now(),
            reason,
        };
        let action =
            ActionPerformed::new(actor, "finance.month_period.reopen", "month_close", live.id)
                .after(json!({
                    "month": month_text(month),
                    "cause": "month_reopen",
                    "reason": reopen.reason.as_str(),
                }))
                .personal_fields(PERSONAL_FIELDS);
        match self.months.reopen_month(&reopen, &action, &[]).await? {
            MonthReopenWrite::Reopened => {}
            MonthReopenWrite::NotClosed => return Err(month_not_closed()),
        }
        let data = MonthReader::new(self.reader.clone(), self.months.clone())
            .detail(actor, month)
            .await?;
        Ok(ReopenMonthResponse { data })
    }
}

#[cfg(test)]
mod tests;
