use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::{FakeFinance, gives_an_advance_back};
use crate::application::repositories::traits::expense_report_repository::{
    ExpenseLine, ExpenseRange, ExpenseReportRepository,
};
use crate::application::repositories::traits::title_repository::TitleRepository;
use crate::enterprise::entities::settlement::SettlementKind;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

type Key = (Uuid, bool, Option<Uuid>);

#[async_trait]
impl ExpenseReportRepository for FakeFinance {
    async fn sums(
        &self,
        company_id: Uuid,
        range: ExpenseRange,
        with_due: bool,
    ) -> Result<Vec<ExpenseLine>, RepositoryError> {
        let bills: Vec<Uuid> = self.state().titles.iter().map(Title::id).collect();
        let undone = self.undone_bills(company_id, &bills).await?;
        let state = self.state();
        let within = |date| date >= range.from && date <= range.to;
        let category = |id: Uuid| state.categories.iter().find(|category| category.id() == id);
        let mut lines: BTreeMap<Key, (i64, i64, i64, i64, i64, i64)> = BTreeMap::new();
        for title in state.titles.iter().filter(|title| {
            title.company_id() == company_id
                && !title.is_removed()
                && title.kind() == TitleKind::Payable
        }) {
            let Some(category) = category(title.category_id()) else {
                continue;
            };
            if category.kind() != CategoryKind::Expense {
                continue;
            }
            let payroll =
                matches!(title.origin(), TitleOrigin::EmployeePayment(_)) || category.is_payroll();
            let key = (category.id(), payroll, title.partner_id());
            if with_due && !(state.undone_left_zero && title.is_reversed()) {
                let due: i64 = title
                    .installments()
                    .iter()
                    .filter(|installment| within(installment.due_on()))
                    .map(|installment| {
                        if undone.contains(&title.id()) {
                            installment.settled()
                        } else {
                            installment.amount()
                        }
                    })
                    .sum();
                if due != 0 {
                    lines.entry(key).or_default().2 += due;
                }
            }
            for settlement in state.settlements.iter().filter(|settlement| {
                settlement.title_id() == title.id()
                    && !settlement.is_removed()
                    && within(settlement.settled_on())
            }) {
                let purpose = settlement.offset_id().and_then(|offset_id| {
                    state
                        .offsets
                        .iter()
                        .find(|offset| offset.id() == offset_id)
                        .map(|offset| offset.purpose())
                });
                let entry = lines.entry(key).or_default();
                match purpose {
                    Some(OffsetPurpose::CreditorForgave) => entry.3 += settlement.net(),
                    Some(
                        OffsetPurpose::NotCharged
                        | OffsetPurpose::IntercompanyNotCharged
                        | OffsetPurpose::ContractAdvance
                        | OffsetPurpose::Reversal,
                    ) => {}
                    Some(OffsetPurpose::PaidByOther) => {
                        entry.0 += settlement.net();
                        entry.4 += settlement.net();
                    }
                    Some(OffsetPurpose::Encontro) => {
                        entry.0 += settlement.net();
                        entry.5 += settlement.net();
                    }
                    _ => {
                        entry.0 += settlement.net();
                        if matches!(settlement.kind(), SettlementKind::Offset { .. }) {
                            entry.1 += settlement.net();
                        }
                    }
                }
            }
        }
        for transaction in state.transactions.iter().filter(|transaction| {
            transaction.company_id() == company_id
                && !transaction.is_removed()
                && (transaction.direction() == CashDirection::Out
                    || gives_an_advance_back(&state, transaction.id()))
                && within(transaction.occurred_on())
        }) {
            let TransactionOrigin::Manual(category_id) = transaction.origin() else {
                continue;
            };
            let Some(category) = category(category_id) else {
                continue;
            };
            if category.kind() != CategoryKind::Expense {
                continue;
            }
            lines
                .entry((category_id, category.is_payroll(), None))
                .or_default()
                .0 += if gives_an_advance_back(&state, transaction.id()) {
                -transaction.amount()
            } else {
                transaction.amount()
            };
        }
        Ok(lines
            .into_iter()
            .map(
                |(
                    (category_id, payroll, payee_id),
                    (paid, offset_paid, due, forgiven, paid_by_other, encontro_paid),
                )| {
                    ExpenseLine {
                        category_id,
                        payroll,
                        payee_id,
                        paid,
                        offset_paid,
                        due,
                        forgiven,
                        paid_by_other,
                        encontro_paid,
                    }
                },
            )
            .collect())
    }
}
