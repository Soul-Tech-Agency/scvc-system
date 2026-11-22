mod application;
mod enterprise;
mod infra;

use std::sync::Arc;

use axum::Router;
use shared_kernel::events::EventSubscriber;
use shared_kernel::value_objects::CompanyKind;
use sqlx::migrate::Migrator;
use sqlx::{Acquire, PgPool, Postgres};

pub use application::ports::actor_directory::ActorDirectory;
pub use application::usecases::partition::ensure::{
    EnsurePartitionsRequest, EnsurePartitionsResponse, EnsurePartitionsUseCase,
};
pub use application::usecases::records::ungroup::{
    UngroupPurgedUsersResponse, UngroupPurgedUsersUseCase,
};
pub use infra::http::ApiDoc;

pub const PERMISSIONS: &[&str] = &["request_record:read", "change_record:read"];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    MIGRATOR.run(db).await?;
    Ok(())
}

pub fn router(pool: PgPool, directory: Arc<dyn ActorDirectory>) -> Router {
    infra::http::router(pool, directory)
}

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    infra::events::subscribers(pool)
}

pub fn ensure_partitions_usecase(pool: PgPool) -> EnsurePartitionsUseCase {
    EnsurePartitionsUseCase::new(Arc::new(infra::database::PgPartitionRepository::new(pool)))
}

pub fn ungroup_purged_users_usecase(pool: PgPool) -> UngroupPurgedUsersUseCase {
    UngroupPurgedUsersUseCase::new(
        Arc::new(infra::database::PgRequestRecordRepository::new(
            pool.clone(),
        )),
        Arc::new(infra::database::PgChangeRecordRepository::new(pool.clone())),
        Arc::new(infra::database::PgPurgedSubjectRepository::new(pool)),
    )
}
