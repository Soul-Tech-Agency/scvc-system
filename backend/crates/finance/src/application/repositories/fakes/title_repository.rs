use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::title_repository::{
    TitleFilter, TitlePage, TitleRepository, TitleStatusFilter,
};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

fn matches(title: &Title, filter: &TitleFilter, today: NaiveDate) -> bool {
    filter.kind.is_none_or(|kind| title.kind() == kind)
        && filter
            .partner_id
            .is_none_or(|id| title.partner_id() == Some(id))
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
        && filter.status.is_none_or(|status| match status {
            TitleStatusFilter::Open => title.open_amount() > 0,
            TitleStatusFilter::Overdue => title.is_overdue(today),
            TitleStatusFilter::Settled => title.open_amount() == 0,
        })
        && (filter.due == Default::default()
            || title
                .installments()
                .iter()
                .any(|installment| filter.due.contains(installment.due_on())))
}

#[async_trait]
impl TitleRepository for FakeFinance {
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
                    && origins.contains(&title.origin())
            })
            .cloned()
            .map(Title::reloaded)
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<TitlePage, RepositoryError> {
        let mut titles: Vec<Title> = self
            .state()
            .titles
            .iter()
            .filter(|title| title.company_id() == company_id && !title.is_removed())
            .filter(|title| matches(title, filter, today))
            .cloned()
            .collect();
        titles.sort_by(|a, b| {
            let next = |title: &Title| (title.next_due_on().is_none(), title.next_due_on());
            next(a)
                .cmp(&next(b))
                .then(b.created_at().cmp(&a.created_at()))
                .then(b.id().cmp(&a.id()))
        });
        let open_amount = titles.iter().map(Title::open_amount).sum();
        let overdue_amount = titles.iter().map(|title| title.overdue_amount(today)).sum();
        let page = paginate(titles, page);
        Ok(TitlePage {
            items: page.items,
            total: page.total,
            open_amount,
            overdue_amount,
        })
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
