mod layouts;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::get;
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::repositories::LayoutRepository;
use crate::application::usecases::{company_layout, layout};
use crate::infra::database::PgLayoutRepository;

pub(crate) const BODY_LIMIT: usize = 64 * 1024;

#[derive(OpenApi)]
#[openapi(
    paths(
        layouts::get,
        layouts::save,
        layouts::reset,
        layouts::get_default,
        layouts::save_default,
        layouts::reset_default,
    ),
    components(schemas(shared_kernel::http::ErrorBody)),
    tags((name = "dashboard", description = "Painel inicial: o layout de cada membro e o padrão da empresa"))
)]
pub struct ApiDoc;

pub(crate) struct UseCases {
    get: layout::get::GetDashboardUseCase,
    save: layout::save::SaveDashboardUseCase,
    reset: layout::reset::ResetDashboardUseCase,
    get_default: company_layout::get::GetCompanyDashboardUseCase,
    save_default: company_layout::save::SaveCompanyDashboardUseCase,
    reset_default: company_layout::reset::ResetCompanyDashboardUseCase,
}

pub(crate) type State = axum::extract::State<Arc<UseCases>>;

pub(crate) fn router(pool: PgPool) -> Router {
    router_with(Arc::new(PgLayoutRepository::new(pool)))
}

pub(crate) fn router_with(layouts: Arc<dyn LayoutRepository>) -> Router {
    let usecases = Arc::new(UseCases {
        get: layout::get::GetDashboardUseCase::new(layouts.clone()),
        save: layout::save::SaveDashboardUseCase::new(layouts.clone()),
        reset: layout::reset::ResetDashboardUseCase::new(layouts.clone()),
        get_default: company_layout::get::GetCompanyDashboardUseCase::new(layouts.clone()),
        save_default: company_layout::save::SaveCompanyDashboardUseCase::new(layouts.clone()),
        reset_default: company_layout::reset::ResetCompanyDashboardUseCase::new(layouts),
    });

    Router::new()
        .route(
            "/dashboard",
            get(layouts::get).put(layouts::save).delete(layouts::reset),
        )
        .route(
            "/dashboard/default",
            get(layouts::get_default)
                .put(layouts::save_default)
                .delete(layouts::reset_default),
        )
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .with_state(usecases)
}
