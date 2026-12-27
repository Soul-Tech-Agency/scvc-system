use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, UseCaseError, now};

use super::member;
use crate::application::catalog::reads_payroll;
use crate::application::ports::catalog_options::{
    AccountOption, CatalogOptions, CategoryOption, ProductOption,
};
use crate::application::ports::harvest_calendar::Harvest;
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::metric::Metric;
use crate::enterprise::value_objects::ready_chart::ChartId;

pub struct GetDashboardCatalogRequest {
    pub company_kind: CompanyKind,
}

pub struct OfferedMetric {
    pub metric: Metric,
    pub reads_month_end: bool,
}

pub struct DashboardCatalog {
    pub metrics: Vec<OfferedMetric>,
    pub charts: Vec<ChartId>,
    pub categories: Vec<CategoryOption>,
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
            .filter(|metric| {
                !metric.reads_only_month() && metric.offered_to(actor, request.company_kind)
            })
            .map(|metric| OfferedMetric {
                metric,
                reads_month_end: metric.month_end_readable_by(actor),
            })
            .collect();
        let charts = ChartId::ALL
            .iter()
            .copied()
            .filter(|chart| chart.offered_to(actor, request.company_kind))
            .collect();
        let categories = if actor.has("category:read") {
            let sees_payroll = reads_payroll(actor);
            let mut categories = self.options.categories(company_id).await?;
            categories.retain(|category| sees_payroll || !category.is_payroll);
            categories
        } else {
            Vec::new()
        };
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
                charts,
                categories,
                accounts,
                products,
                harvests,
                today: brasilia_date(now()),
            },
        })
    }
}
