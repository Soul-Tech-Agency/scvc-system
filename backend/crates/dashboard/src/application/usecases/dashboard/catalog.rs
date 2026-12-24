use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, UseCaseError, now};

use super::member;
use crate::application::ports::catalog_options::{AccountOption, CatalogOptions, ProductOption};
use crate::application::ports::harvest_calendar::Harvest;
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::metric::Metric;

pub struct GetDashboardCatalogRequest {
    pub company_kind: CompanyKind,
}

pub struct DashboardCatalog {
    pub metrics: Vec<Metric>,
    pub accounts: Vec<AccountOption>,
    pub products: Vec<ProductOption>,
    pub harvests: Vec<Harvest>,
    pub today: NaiveDate,
}

pub struct GetDashboardCatalogResponse {
    pub data: DashboardCatalog,
}

pub struct GetDashboardCatalogUseCase {
    options: Arc<dyn CatalogOptions>,
}

impl GetDashboardCatalogUseCase {
    pub fn new(options: Arc<dyn CatalogOptions>) -> Self {
        Self { options }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDashboardCatalogRequest,
    ) -> Result<GetDashboardCatalogResponse, UseCaseError> {
        member(actor)?;
        let company_id = actor.company_id();
        let metrics = Metric::ALL
            .iter()
            .copied()
            .filter(|metric| metric.offered_to(actor, request.company_kind))
            .collect();
        let accounts = if actor.has("account:read") {
            self.options.accounts(company_id).await?
        } else {
            Vec::new()
        };
        let products = if actor.has("product:read") {
            self.options.products(company_id).await?
        } else {
            Vec::new()
        };
        let harvests = if actor.has("harvest:read") {
            self.options.harvests(company_id).await?
        } else {
            Vec::new()
        };
        Ok(GetDashboardCatalogResponse {
            data: DashboardCatalog {
                metrics,
                accounts,
                products,
                harvests,
                today: brasilia_date(now()),
            },
        })
    }
}
