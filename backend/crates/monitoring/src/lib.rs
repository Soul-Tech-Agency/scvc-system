mod application;
mod enterprise;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::gateways::media_server::{LivePath, MediaServer};

pub const PERMISSIONS: &[&str] = &[
    "camera:create",
    "camera:read",
    "camera:update",
    "camera:delete",
    "camera:watch",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}
