mod cost;

use std::sync::Arc;

use axum::Router;
use axum::routing::get;
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::DryingCostItemRepository;
use crate::application::usecases::cost_item::get::GetDryingCostItemsUseCase;
use crate::application::usecases::cost_item::update::UpdateDryingCostItemsUseCase;
use crate::application::usecases::report::cost::DryingCostReportUseCase;
use crate::infra::database::cost_item_repository::PgDryingCostItemRepository;

struct UseCases {
    get_cost_items: GetDryingCostItemsUseCase,
    update_cost_items: UpdateDryingCostItemsUseCase,
    cost_report: DryingCostReportUseCase,
}

type DryingState = axum::extract::State<Arc<UseCases>>;

pub fn router(
    pool: PgPool,
    finance: Arc<dyn FinanceDirectory>,
    tickets: Arc<dyn TicketDirectory>,
    products: Arc<dyn ProductCatalog>,
) -> Router {
    let cost_items: Arc<dyn DryingCostItemRepository> =
        Arc::new(PgDryingCostItemRepository::new(pool));

    let usecases = UseCases {
        get_cost_items: GetDryingCostItemsUseCase::new(cost_items.clone(), finance.clone()),
        update_cost_items: UpdateDryingCostItemsUseCase::new(cost_items.clone(), finance.clone()),
        cost_report: DryingCostReportUseCase::new(cost_items, finance, tickets, products),
    };

    Router::new()
        .route(
            "/drying/cost-items",
            get(cost::get_items).put(cost::update_items),
        )
        .route("/drying/reports/cost", get(cost::report))
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(cost::get_items, cost::update_items, cost::report),
    components(schemas(
        cost::CostItemInput,
        cost::UpdateCostItemsBody,
        cost::CostItemData,
        cost::CostItemsData,
        cost::CostItemsBody,
        cost::ReportItemData,
        cost::ReportProductData,
        cost::CostReportData,
        cost::CostReportBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "drying", description = "The drying and cleaning cost per saca, and the drying log"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
