mod application;
mod enterprise;
mod infra;

use std::sync::Arc;

use axum::Router;
use shared_kernel::events::EventSubscriber;
use shared_kernel::value_objects::{CompanyKind, PermissionKinds};
use sqlx::{Acquire, PgPool, Postgres};

pub use application::config::AuthConfig;
pub use application::ports::user_directory::{Contact, DirectoryUser, UserDirectory};
pub use application::queries::authenticate_key::{AuthenticatedKey, authenticate_key};
pub use application::queries::authenticate_session::{AuthenticatedSession, authenticate_session};
pub use application::queries::find_key_names::find_key_names;
pub use application::usecases::clean_up::{CleanUpRequest, CleanUpResponse, CleanUpUseCase};
pub use infra::http::ApiDoc;
pub use infra::http::cookie::{SESSION_COOKIE, expired_session_cookie};
pub use infra::http::extensions::{ClientInfo, CurrentSession};

pub const PERMISSIONS: &[&str] = &[
    "integration_key:create",
    "integration_key:read",
    "integration_key:update",
    "integration_key:delete",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    infra::database::MIGRATOR.run(db).await?;
    Ok(())
}

pub fn router(
    pool: PgPool,
    users: Arc<dyn UserDirectory>,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
    config: AuthConfig,
) -> Router {
    infra::http::router(pool, users, permission_catalog, permission_kinds, config)
}

pub fn subscribers(pool: PgPool, config: AuthConfig) -> Vec<Arc<dyn EventSubscriber>> {
    infra::events::subscribers(pool, config)
}

pub fn clean_up_usecase(pool: PgPool) -> CleanUpUseCase {
    infra::database::clean_up_usecase(pool)
}
