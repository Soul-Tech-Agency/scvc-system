use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{CompanyWithdrawalView, views};
use crate::application::repositories::traits::company_withdrawal_repository::CompanyWithdrawalFilter;
use crate::application::usecases::{Labels, Ports, Repositories, page, parse};
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Default)]
pub struct ListCompanyWithdrawalsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub ticket_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
}

/// Of the whole filter. Without a status in it, what became a sale or was undone is left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyWithdrawalTotals {
    pub quantity: i64,
    pub cost: Option<i64>,
    pub quantity_without_cost: i64,
}

pub struct ListCompanyWithdrawalsResponse {
    pub data: Vec<CompanyWithdrawalView>,
    pub meta: PageMeta,
    pub totals: CompanyWithdrawalTotals,
    pub labels: Labels,
}

pub struct ListCompanyWithdrawalsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListCompanyWithdrawalsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCompanyWithdrawalsRequest,
    ) -> Result<ListCompanyWithdrawalsResponse, UseCaseError> {
        actor.require("sale:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = CompanyWithdrawalFilter {
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            status: parse(request.status.as_deref())?,
            period: DatePeriod::new(request.from, request.to)?,
            ticket_id: request.ticket_id,
            movement_id: request.movement_id,
        };

        let withdrawals = &self.repositories.company_withdrawals;
        let rows = withdrawals.list(actor.company_id(), &filter, &page).await?;
        let groups = withdrawals.groups(actor.company_id(), &filter).await?;
        let mut totals = CompanyWithdrawalTotals::default();
        for group in &groups {
            totals.quantity += group.quantity;
            match group.cost.filter(|_| actor.has("finance_report:read")) {
                Some(cost) => totals.cost = Some(totals.cost.unwrap_or(0) + cost),
                None => totals.quantity_without_cost += group.quantity,
            }
        }
        let (data, labels) =
            views(&self.repositories, &self.ports, actor, rows.items, &groups).await?;

        Ok(ListCompanyWithdrawalsResponse {
            data,
            meta: PageMeta::new(&page, rows.total),
            totals,
            labels,
        })
    }
}
