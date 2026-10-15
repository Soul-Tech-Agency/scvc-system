mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::gateways::message_gateway::{Message, MessageGateway};
pub use application::ports::recipient_directory::{MemberRecipient, Recipient, RecipientDirectory};
pub use infra::Settings;
pub use infra::events::subscribers;
pub use infra::gateways::channel_router::ChannelRouter;
pub use infra::gateways::evolution::{EvolutionGateway, EvolutionSettings};
pub use infra::gateways::log::LogGateway;
pub use infra::gateways::smtp::{SmtpGateway, SmtpSettings};

pub const PERMISSIONS: &[&str] = &[];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_no_permissions() {
        assert!(PERMISSIONS.is_empty());
    }

    #[test]
    fn serves_both_company_kinds() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }
}
