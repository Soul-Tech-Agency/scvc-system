mod application;
mod enterprise;
mod infra;

use std::sync::Arc;

use axum::Router;
use shared_kernel::events::EventSubscriber;
use shared_kernel::value_objects::{CompanyKind, PermissionKinds};
use sqlx::migrate::Migrator;
use sqlx::{Acquire, PgPool, Postgres};

pub use application::ports::stock_directory::StockDirectory;
pub use application::queries::{
    CompanySummary, Contact, MemberContact, Membership, PartnerDetails, PartnerSummary,
    UserContact, UserSummary, find_companies, find_member_contacts, find_member_names,
    find_membership, find_partner_details, find_partner_ids_including_removed, find_partners,
    find_user_by_contact, find_user_contacts,
};
pub use application::usecases::user::purge_unconfirmed::{
    PurgeUnconfirmedUsersRequest, PurgeUnconfirmedUsersResponse, PurgeUnconfirmedUsersUseCase,
};
pub use application::usecases::user::start_scheduled_purges::{
    StartScheduledUserPurgesRequest, StartScheduledUserPurgesResponse,
    StartScheduledUserPurgesUseCase,
};
pub use infra::http::ApiDoc;

pub const PERMISSIONS: &[&str] = &[
    "company:update",
    "member:create",
    "member:read",
    "member:update",
    "member:delete",
    "member_contact:read",
    "partner:create",
    "partner:read",
    "partner:update",
    "partner:delete",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    MIGRATOR.run(db).await?;
    Ok(())
}

pub fn router(
    pool: PgPool,
    permission_catalog: Arc<[&'static str]>,
    permission_kinds: PermissionKinds,
    stock: Arc<dyn StockDirectory>,
) -> Router {
    infra::http::router(pool, permission_catalog, permission_kinds, stock)
}

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    infra::events::subscribers(pool)
}

pub fn purge_unconfirmed_users_usecase(pool: PgPool) -> PurgeUnconfirmedUsersUseCase {
    infra::database::purge_unconfirmed_users_usecase(pool)
}

pub fn start_scheduled_user_purges_usecase(
    pool: PgPool,
    permission_catalog: Arc<[&'static str]>,
) -> StartScheduledUserPurgesUseCase {
    infra::database::start_scheduled_user_purges_usecase(pool, permission_catalog)
}
