use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::credit_card_repository::BillLine;
use crate::application::usecases::Repositories;
use crate::application::usecases::period_close::months::checked_month;
use crate::application::usecases::period_close::require_owner_user;
use crate::enterprise::entities::bank_statement::last_day;
use crate::enterprise::entities::credit_card::BillFigures;

pub struct GetBillToCloseRequest {
    pub account_id: Uuid,
    pub month: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillToClose {
    pub month: NaiveDate,
    pub closes_on: NaiveDate,
    pub total: i64,
    pub credit_in: i64,
    /// AC-32b: dated from the closing to the month's end, so on a later bill.
    pub not_printed: Vec<BillLine>,
    pub not_printed_due_on: Option<NaiveDate>,
}

impl BillToClose {
    /// What the bank prints: the total less the credit of the bill before.
    pub fn figure(&self) -> i64 {
        self.total - self.credit_in
    }
}

pub struct GetBillToCloseResponse {
    pub data: BillToClose,
}

pub struct GetBillToCloseUseCase {
    repositories: Repositories,
}

/// The month's (total, credit received), with or without a bill of its own (ADR 0053 D7).
fn compared(figures: &[BillFigures], month: NaiveDate) -> (i64, i64) {
    figures
        .iter()
        .rev()
        .find(|figures| figures.bill.month <= month)
        .map_or((0, 0), |last| {
            if last.bill.month == month {
                (last.total, last.credit_in)
            } else {
                (0, last.credit_out)
            }
        })
}

impl GetBillToCloseUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// The permission of closing the month; it writes nothing.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetBillToCloseRequest,
    ) -> Result<GetBillToCloseResponse, UseCaseError> {
        require_owner_user(actor)?;
        let month = checked_month(request.month)?;
        let company_id = actor.company_id();
        self.repositories
            .accounts
            .find(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let card = self
            .repositories
            .credit_cards
            .of_accounts(company_id, &[request.account_id])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("account"))?;
        let figures = self
            .repositories
            .credit_cards
            .figures(company_id, card.card_id())
            .await?;
        let closes_on = figures
            .iter()
            .find(|figures| figures.bill.month == month)
            .map_or_else(|| card.bill(month).closes_on, |found| found.bill.closes_on);
        let (total, credit_in) = compared(&figures, month);
        let outside = self
            .repositories
            .credit_cards
            .entries_outside(
                company_id,
                card.card_id(),
                month,
                closes_on,
                last_day(month),
            )
            .await?;

        Ok(GetBillToCloseResponse {
            data: BillToClose {
                month,
                closes_on,
                total,
                credit_in,
                not_printed_due_on: outside.first().map(|(_, due_on)| *due_on),
                not_printed: outside.into_iter().map(|(line, _)| line).collect(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::credit_card::CardBill;

    fn figures(month: &str, total: i64, credit_in: i64, credit_out: i64) -> BillFigures {
        let month: NaiveDate = month.parse().unwrap();
        BillFigures {
            bill: CardBill {
                id: Uuid::now_v7(),
                company_id: Uuid::nil(),
                card_id: Uuid::nil(),
                month,
                closes_on: month,
                due_on: month,
            },
            total,
            paid: 0,
            taken: 0,
            credit_in,
            credit_out,
            open_amount: 0,
        }
    }

    #[test]
    fn a_month_without_a_bill_compares_the_credit_of_the_last_one_before() {
        let all = [
            figures("2026-01-01", -10_000, 0, 10_000),
            figures("2026-03-01", 50_000, 10_000, 0),
        ];

        for (month, expected) in [
            ("2025-12-01", (0, 0)),
            ("2026-01-01", (-10_000, 0)),
            ("2026-02-01", (0, 10_000)),
            ("2026-03-01", (50_000, 10_000)),
            ("2026-04-01", (0, 0)),
        ] {
            assert_eq!(compared(&all, month.parse().unwrap()), expected, "{month}");
        }
    }
}
