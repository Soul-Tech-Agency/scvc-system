mod company_purged;
mod user_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::usecases::dashboard::purge_of_company::PurgeCompanyDashboardsUseCase;
use crate::application::usecases::dashboard::purge_of_user::PurgeUserDashboardsUseCase;
use crate::infra::database::dashboard_repository::PgDashboardRepository;
use company_purged::CompanyPurgedSubscriber;
use user_purged::UserPurgedSubscriber;

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let dashboards = Arc::new(PgDashboardRepository::new(pool));
    vec![
        Arc::new(UserPurgedSubscriber::new(PurgeUserDashboardsUseCase::new(
            dashboards.clone(),
        ))),
        Arc::new(CompanyPurgedSubscriber::new(
            PurgeCompanyDashboardsUseCase::new(dashboards),
        )),
    ]
}
