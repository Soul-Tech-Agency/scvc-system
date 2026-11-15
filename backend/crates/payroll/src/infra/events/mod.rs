mod company_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::company::purge::PurgeCompanyPayrollUseCase;
use crate::infra::database::purge_repository::PgPurgeRepository;
use company_purged::CompanyPurgedSubscriber;

pub fn subscribers(pool: PgPool, storage: Arc<dyn FileStorage>) -> Vec<Arc<dyn EventSubscriber>> {
    vec![Arc::new(CompanyPurgedSubscriber::new(
        PurgeCompanyPayrollUseCase::new(Arc::new(PgPurgeRepository::new(pool)), storage),
    ))]
}
