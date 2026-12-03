mod enums;
mod harvests;
mod movements;
mod products;
mod stock_balances;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};

use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::usecases::{harvest, movement, product, stock_balance};
use crate::infra::database::{
    PgHarvestRepository, PgMovementRepository, PgProductRepository, PgStockBalanceRepository,
};

#[derive(OpenApi)]
#[openapi(
    paths(
        products::register,
        products::list,
        products::get,
        products::update,
        products::remove,
        products::purge,
        harvests::register,
        harvests::list,
        harvests::get,
        harvests::update,
        harvests::remove,
        harvests::purge,
        harvests::costs,
        movements::register,
        movements::list,
        movements::get,
        movements::reverse,
        stock_balances::list,
        stock_balances::summary,
        stock_balances::totals,
    ),
    components(schemas(shared_kernel::http::ErrorBody, shared_kernel::PageMeta)),
    tags((name = "inventory", description = "Produtos, safras, movimentos e saldos de estoque"))
)]
pub struct ApiDoc;

pub(crate) struct UseCases {
    register_product: product::register::RegisterProductUseCase,
    list_products: product::list::ListProductsUseCase,
    get_product: product::get::GetProductUseCase,
    update_product: product::update::UpdateProductUseCase,
    remove_product: product::remove::RemoveProductUseCase,
    purge_product: product::purge::PurgeProductUseCase,
    register_harvest: harvest::register::RegisterHarvestUseCase,
    list_harvests: harvest::list::ListHarvestsUseCase,
    get_harvest: harvest::get::GetHarvestUseCase,
    update_harvest: harvest::update::UpdateHarvestUseCase,
    remove_harvest: harvest::remove::RemoveHarvestUseCase,
    purge_harvest: harvest::purge::PurgeHarvestUseCase,
    harvest_costs: harvest::costs::HarvestCostsUseCase,
    register_movement: movement::register::RegisterMovementUseCase,
    list_movements: movement::list::ListMovementsUseCase,
    get_movement: movement::get::GetMovementUseCase,
    reverse_movement: movement::reverse::ReverseMovementUseCase,
    list_stock_balances: stock_balance::list::ListStockBalancesUseCase,
    summarize_stock: stock_balance::summary::SummarizeStockUseCase,
    total_stock_balances: stock_balance::totals::TotalStockBalancesUseCase,
}

pub(crate) type State = axum::extract::State<Arc<UseCases>>;

pub(crate) fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    memberships: Arc<dyn MembershipDirectory>,
    companies: Arc<dyn CompanyDirectory>,
) -> Router {
    let products = Arc::new(PgProductRepository::new(pool.clone()));
    let harvests = Arc::new(PgHarvestRepository::new(pool.clone()));
    let movements = Arc::new(PgMovementRepository::new(pool.clone()));
    let balances = Arc::new(PgStockBalanceRepository::new(pool));

    let usecases = Arc::new(UseCases {
        register_product: product::register::RegisterProductUseCase::new(products.clone()),
        list_products: product::list::ListProductsUseCase::new(products.clone()),
        get_product: product::get::GetProductUseCase::new(products.clone()),
        update_product: product::update::UpdateProductUseCase::new(products.clone()),
        remove_product: product::remove::RemoveProductUseCase::new(products.clone()),
        purge_product: product::purge::PurgeProductUseCase::new(products.clone()),
        register_harvest: harvest::register::RegisterHarvestUseCase::new(harvests.clone()),
        list_harvests: harvest::list::ListHarvestsUseCase::new(harvests.clone()),
        get_harvest: harvest::get::GetHarvestUseCase::new(harvests.clone()),
        update_harvest: harvest::update::UpdateHarvestUseCase::new(harvests.clone()),
        remove_harvest: harvest::remove::RemoveHarvestUseCase::new(harvests.clone()),
        purge_harvest: harvest::purge::PurgeHarvestUseCase::new(harvests.clone()),
        harvest_costs: harvest::costs::HarvestCostsUseCase::new(harvests.clone()),
        register_movement: movement::register::RegisterMovementUseCase::new(
            movements.clone(),
            products.clone(),
            harvests,
            partners.clone(),
            memberships,
            companies,
        ),
        list_movements: movement::list::ListMovementsUseCase::new(movements.clone()),
        get_movement: movement::get::GetMovementUseCase::new(movements.clone()),
        reverse_movement: movement::reverse::ReverseMovementUseCase::new(
            movements, products, partners,
        ),
        list_stock_balances: stock_balance::list::ListStockBalancesUseCase::new(balances.clone()),
        summarize_stock: stock_balance::summary::SummarizeStockUseCase::new(balances.clone()),
        total_stock_balances: stock_balance::totals::TotalStockBalancesUseCase::new(balances),
    });

    Router::new()
        .route("/products", post(products::register).get(products::list))
        .route(
            "/products/{id}",
            get(products::get)
                .patch(products::update)
                .delete(products::remove),
        )
        .route("/products/{id}/purge", post(products::purge))
        .route("/harvests", post(harvests::register).get(harvests::list))
        .route(
            "/harvests/{id}",
            get(harvests::get)
                .patch(harvests::update)
                .delete(harvests::remove),
        )
        .route("/harvests/{id}/purge", post(harvests::purge))
        .route("/harvests/{id}/costs", get(harvests::costs))
        .route("/movements", post(movements::register).get(movements::list))
        .route("/movements/{id}", get(movements::get))
        .route("/movements/{id}/reverse", post(movements::reverse))
        .route("/stock-balances", get(stock_balances::list))
        .route("/stock-balances/summary", get(stock_balances::summary))
        .route("/stock-balances/totals", get(stock_balances::totals))
        .with_state(usecases)
}
