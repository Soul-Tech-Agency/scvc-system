mod application;
mod enterprise;
mod infra;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::value_objects::CompanyKind;
use sqlx::migrate::Migrator;
use sqlx::{Acquire, PgPool, Postgres};

pub use application::config::NotificationConfig;
pub use application::gateways::message_gateway::{Message, MessageGateway};
pub use application::ports::recipient_directory::{
    MemberRecipient, RecipientDirectory, UserRecipient,
};
pub use application::usecases::delivery::purge_old::{
    PurgeOldDeliveriesRequest, PurgeOldDeliveriesResponse, PurgeOldDeliveriesUseCase,
};
pub use enterprise::value_objects::Template;
pub use infra::gateways::{
    ChannelRouter, EvolutionConfig, EvolutionGateway, LogGateway, SmtpConfig, SmtpGateway,
};

pub const PERMISSIONS: &[&str] = &[];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    MIGRATOR.run(db).await?;
    Ok(())
}

pub fn subscribers(
    pool: PgPool,
    gateway: Arc<dyn MessageGateway>,
    recipients: Arc<dyn RecipientDirectory>,
    config: NotificationConfig,
) -> Vec<Arc<dyn EventSubscriber>> {
    infra::events::subscribers(pool, gateway, recipients, config)
}

pub fn purge_old_deliveries_usecase(pool: PgPool) -> PurgeOldDeliveriesUseCase {
    PurgeOldDeliveriesUseCase::new(Arc::new(infra::database::PgDeliveryRepository::new(pool)))
}
