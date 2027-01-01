use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use super::shareholder_repository::is_payroll;
use super::{FakeFinance, paginate};
use crate::application::repositories::traits::title_repository::{
    TitleAuthor, TitleFilter, TitlePage, TitleRepository, TitleStatusFilter,
};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{Title, title_status};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

fn matches(
    title: &Title,
    filter: &TitleFilter,
    today: NaiveDate,
    not_charged: i64,
    reversed: i64,
) -> bool {
    let status = title_status(title, not_charged, reversed);
    filter.kind.is_none_or(|kind| title.kind() == kind)
        && filter.partner_id.is_none_or(|id| {
            title.partner_id() == Some(id)
                || title.installments().iter().any(|installment| {
                    installment
                        .reimbursement()
                        .is_some_and(|owed| owed.partner_id == id)
                })
        })
        && filter
            .category_id
            .is_none_or(|id| title.category_id() == id)
        && filter.origin.is_none_or(|kind| {
            title.origin().kind() == kind
                || (kind == TitleOriginKind::Sale
                    && title.origin().kind() == TitleOriginKind::SaleAllocation)
        })
        && filter
            .origin_id
            .is_none_or(|id| title.origin().id() == Some(id))
        && filter
            .planting_id
            .is_none_or(|id| title.planting_id() == Some(id))
        && filter
            .machine_id
            .is_none_or(|id| title.machine_id() == Some(id))
        && filter.status.is_none_or(|wanted| match wanted {
            TitleStatusFilter::Open => title.open_amount() > 0,
            TitleStatusFilter::Overdue => title.is_overdue(today),
            TitleStatusFilter::Settled => status == "settled",
            TitleStatusFilter::NotCharged => status == "not_charged",
            TitleStatusFilter::Reversed => status == "reversed",
        })
        && (!filter.not_charged || not_charged > 0)
        && (filter.due == Default::default()
            || title
                .installments()
                .iter()
                .any(|installment| filter.due.contains(installment.due_on())))
}

#[async_trait]
impl TitleRepository for FakeFinance {
    async fn author(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TitleAuthor>, RepositoryError> {
        let state = self.state();
        Ok(state
            .titles
            .iter()
            .any(|title| title.company_id() == company_id && title.id() == id)
            .then(|| state.title_authors.get(&id).copied())
            .flatten())
    }

    async fn authors(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, TitleAuthor>, RepositoryError> {
        let state = self.state();
        Ok(state
            .titles
            .iter()
            .filter(|title| title.company_id() == company_id && ids.contains(&title.id()))
            .filter_map(|title| {
                let author = state.title_authors.get(&title.id())?;
                Some((title.id(), *author))
            })
            .collect())
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError> {
        Ok(self
            .find_any(company_id, id)
            .await?
            .filter(|title| !title.is_removed()))
    }

    async fn find_any(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError> {
        Ok(self
            .state()
            .titles
            .iter()
            .find(|title| title.company_id() == company_id && title.id() == id)
            .cloned()
            .map(Title::reloaded))
    }

    async fn find_employee_payment_title_any(
        &self,
        company_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<Title>, RepositoryError> {
        Ok(self
            .state()
            .titles
            .iter()
            .find(|title| {
                title.company_id() == company_id
                    && title.origin() == TitleOrigin::EmployeePayment(payment_id)
            })
            .cloned()
            .map(Title::reloaded))
    }

    async fn by_origins(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<Vec<Title>, RepositoryError> {
        Ok(self
            .state()
            .titles
            .iter()
            .filter(|title| {
                title.company_id() == company_id
                    && !title.is_removed()
                    && !title.is_reversed()
                    && origins.contains(&title.origin())
            })
            .cloned()
            .map(Title::reloaded)
            .collect())
    }

    async fn by_origins_with_history(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<Vec<Title>, RepositoryError> {
        let mut titles: Vec<Title> = self
            .state()
            .titles
            .iter()
            .filter(|title| {
                title.company_id() == company_id
                    && !title.is_removed()
                    && origins.contains(&title.origin())
            })
            .cloned()
            .map(Title::reloaded)
            .collect();
        titles.sort_by_key(|title| (title.origin_seq(), title.id()));
        Ok(titles)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<TitlePage, RepositoryError> {
        let pay = if filter.hide_pay {
            let every: Vec<Uuid> = self.state().titles.iter().map(Title::id).collect();
            self.payroll_among(company_id, &every).await?
        } else {
            HashSet::new()
        };
        let state = self.state();
        let settled_by = |title: &Title, purposes: &[OffsetPurpose]| -> i64 {
            state
                .settlements
                .iter()
                .filter(|settlement| {
                    settlement.title_id() == title.id()
                        && !settlement.is_removed()
                        && settlement.offset_id().is_some_and(|offset_id| {
                            state.offsets.iter().any(|offset| {
                                offset.id() == offset_id
                                    && !offset.is_removed()
                                    && purposes.contains(&offset.purpose())
                            })
                        })
                })
                .map(|settlement| settlement.amount())
                .sum()
        };
        let mut titles: Vec<Title> = state
            .titles
            .iter()
            .filter(|title| title.company_id() == company_id && !title.is_removed())
            .filter(|title| !pay.contains(&title.id()))
            .filter(|title| {
                let not_charged = settled_by(
                    title,
                    &[
                        OffsetPurpose::NotCharged,
                        OffsetPurpose::CreditorForgave,
                        OffsetPurpose::IntercompanyNotCharged,
                    ],
                );
                let reversed = settled_by(title, &[OffsetPurpose::Reversal]);
                matches(title, filter, today, not_charged, reversed)
            })
            .filter(|title| {
                !filter.offsettable
                    || !(title.origin().is_intercompany()
                        || !title.installments().iter().any(|installment| {
                            installment.open() > 0
                                && filter.partner_id.is_some()
                                && title.creditor_of(installment.number()) == filter.partner_id
                        })
                        || matches!(
                            title.origin(),
                            TitleOrigin::EmployeePayment(_) | TitleOrigin::MonthlyWithholding(_)
                        )
                        || state.categories.iter().any(|category| {
                            category.id() == title.category_id()
                                && (category.is_payroll()
                                    || category.system_key() == Some(SystemCategory::WithheldTax))
                        })
                        || state
                            .shareholder_marks
                            .iter()
                            .any(|mark| mark.title_id() == title.id() && mark.is_live()))
            })
            .cloned()
            .collect();
        titles.sort_by(|a, b| {
            let next = |title: &Title| (title.next_due_on().is_none(), title.next_due_on());
            next(a)
                .cmp(&next(b))
                .then(b.created_at().cmp(&a.created_at()))
                .then(b.id().cmp(&a.id()))
        });
        let owed = |overdue: bool| -> i64 {
            titles
                .iter()
                .flat_map(|title| {
                    title
                        .installments()
                        .iter()
                        .filter(|installment| {
                            let creditor = installment
                                .reimbursement()
                                .map(|owed| owed.partner_id)
                                .or(title.partner_id());
                            filter.partner_id.is_none() || creditor == filter.partner_id
                        })
                        .filter(|installment| !overdue || installment.is_overdue(today))
                        .map(|installment| installment.open())
                })
                .sum()
        };
        let (open_amount, overdue_amount) = (owed(false), owed(true));
        let page = paginate(titles, page);
        Ok(TitlePage {
            items: page.items,
            total: page.total,
            open_amount,
            overdue_amount,
        })
    }

    async fn payroll_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        use crate::application::repositories::traits::sharing_repository::SharingRepository as Sharing;

        let bills: Vec<(Uuid, Uuid)> = {
            let state = self.state();
            ids.iter()
                .map(|id| {
                    let paid_by = state
                        .transactions
                        .iter()
                        .find(|transaction| transaction.id() == *id)
                        .and_then(|transaction| match transaction.origin() {
                            TransactionOrigin::Settlement(settlement_id) => Some(settlement_id),
                            _ => None,
                        })
                        .unwrap_or(*id);
                    let settled = state
                        .settlements
                        .iter()
                        .find(|settlement| settlement.id() == paid_by)
                        .map(|settlement| settlement.title_id());
                    (*id, settled.unwrap_or(*id))
                })
                .collect()
        };
        let every: Vec<Uuid> = bills.iter().map(|(_, bill)| *bill).collect();
        let between = Sharing::intercompany_payroll(self, company_id, &every).await?;
        let state = self.state();
        Ok(bills
            .into_iter()
            .filter(|(id, bill)| {
                between.contains(bill)
                    || state.titles.iter().any(|title| {
                        title.company_id() == company_id
                            && title.id() == *bill
                            && is_payroll(&state, title)
                    })
                    || state
                        .employee_payments
                        .iter()
                        .any(|payment| payment.company_id() == company_id && payment.id() == *id)
                    || state.transactions.iter().any(|transaction| {
                        transaction.company_id() == company_id
                            && transaction.id() == *id
                            && state.categories.iter().any(|category| {
                                category.is_payroll()
                                    && transaction.origin().category_id() == Some(category.id())
                            })
                    })
            })
            .map(|(id, _)| id)
            .collect())
    }

    fn undone_left_zero(&self) -> bool {
        self.state().undone_left_zero
    }

    async fn undone_bills(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let titles: Vec<Title> = {
            let state = self.state();
            if !state.undone_left_zero {
                return Ok(HashSet::new());
            }
            state
                .titles
                .iter()
                .filter(|title| title.company_id() == company_id && ids.contains(&title.id()))
                .filter(|title| !title.is_removed() && !title.is_reversed())
                .filter(|title| {
                    let reversed: i64 = state
                        .settlements
                        .iter()
                        .filter(|share| share.title_id() == title.id() && !share.is_removed())
                        .filter(|share| {
                            state.offsets.iter().any(|offset| {
                                Some(offset.id()) == share.offset_id() && offset.is_reversal()
                            })
                        })
                        .map(Settlement::amount)
                        .sum();
                    title.settled() > reversed && !title.is_reimbursed()
                })
                .cloned()
                .collect()
        };
        let origins: Vec<TitleOrigin> = titles.iter().map(Title::origin).collect();
        let statuses = self.origin_statuses(company_id, &origins).await?;
        let state = self.state();
        Ok(titles
            .iter()
            .filter(|title| match title.origin() {
                TitleOrigin::Freight(id) => state
                    .input_purchases
                    .iter()
                    .any(|purchase| purchase.freight_id() == Some(id) && purchase.is_undone()),
                TitleOrigin::Fixation(id) => {
                    let mut loads = state
                        .sales
                        .iter()
                        .filter(|sale| sale.status() != CommercialStatus::Canceled)
                        .filter(|sale| {
                            sale.fixation_items()
                                .any(|item| item.fixation_id() == Some(id))
                        })
                        .peekable();
                    loads.peek().is_some()
                        && loads.all(|sale| sale.status() == CommercialStatus::Reverted)
                }
                origin => origin
                    .id()
                    .and_then(|id| statuses.get(&id))
                    .is_some_and(|status| status == CommercialStatus::Reverted.as_str()),
            })
            .map(Title::id)
            .collect())
    }

    async fn origin_statuses(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        let state = self.state();
        let mut statuses = HashMap::new();
        for origin in origins {
            let status = match origin {
                TitleOrigin::Purchase(id) => state
                    .purchases
                    .iter()
                    .find(|purchase| purchase.company_id() == company_id && purchase.id() == *id)
                    .map(|purchase| purchase.status().as_str()),
                TitleOrigin::Sale(id) => state
                    .sales
                    .iter()
                    .find(|sale| sale.company_id() == company_id && sale.id() == *id)
                    .map(|sale| sale.status().as_str()),
                TitleOrigin::Withdrawal(id) => state
                    .withdrawals
                    .iter()
                    .find(|withdrawal| {
                        withdrawal.company_id() == company_id && withdrawal.id() == *id
                    })
                    .map(|withdrawal| withdrawal.status().as_str()),
                TitleOrigin::ServiceStatement(id) => state
                    .service_statements
                    .iter()
                    .find(|statement| statement.company_id() == company_id && statement.id() == *id)
                    .map(|statement| statement.status().as_str()),
                TitleOrigin::SaleAllocation(id) => state
                    .sales
                    .iter()
                    .find(|sale| {
                        sale.company_id() == company_id
                            && sale
                                .allocations()
                                .active()
                                .iter()
                                .any(|allocation| allocation.id() == *id)
                    })
                    .map(|sale| sale.status().as_str()),
                TitleOrigin::WaiverShortfallCharge(id) => state
                    .shortfall_charges
                    .iter()
                    .find(|charge| charge.company_id() == company_id && charge.id() == *id)
                    .map(|charge| charge.status().as_str()),
                TitleOrigin::InputPurchase(id) => state
                    .input_purchases
                    .iter()
                    .find(|purchase| purchase.company_id() == company_id && purchase.id() == *id)
                    .map(|purchase| purchase.status().as_str()),
                _ => None,
            };
            if let (Some(id), Some(status)) = (origin.id(), status) {
                statuses.insert(id, status.to_string());
            }
        }
        Ok(statuses)
    }
}
