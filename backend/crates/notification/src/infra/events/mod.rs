mod login_code_requested;
mod member_added;
mod tickets_awaiting_stock_detected;
mod user_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::config::NotificationConfig;
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::usecases::delivery::Sender;
use crate::application::usecases::delivery::purge_user::PurgeUserDeliveriesUseCase;
use crate::application::usecases::delivery::send_alert::SendAlertUseCase;
use crate::application::usecases::delivery::send_code::SendCodeUseCase;
use crate::application::usecases::delivery::send_member_added::SendMemberAddedUseCase;
use crate::infra::database::PgDeliveryRepository;

pub(crate) fn subscribers(
    pool: PgPool,
    gateway: Arc<dyn MessageGateway>,
    recipients: Arc<dyn RecipientDirectory>,
    config: NotificationConfig,
) -> Vec<Arc<dyn EventSubscriber>> {
    let deliveries = Arc::new(PgDeliveryRepository::new(pool));
    let sender = || Sender::new(deliveries.clone(), gateway.clone(), config.app_name.clone());
    vec![
        Arc::new(login_code_requested::LoginCodeRequestedSubscriber::new(
            SendCodeUseCase::new(sender()),
        )),
        Arc::new(member_added::MemberAddedSubscriber::new(
            SendMemberAddedUseCase::new(sender(), recipients.clone()),
        )),
        Arc::new(
            tickets_awaiting_stock_detected::TicketsAwaitingStockDetectedSubscriber::new(
                SendAlertUseCase::new(sender(), recipients),
            ),
        ),
        Arc::new(user_purged::UserPurgedSubscriber::new(
            PurgeUserDeliveriesUseCase::new(deliveries.clone()),
        )),
    ]
}
