mod input_purchase_registered;
mod purchase_registered;
mod ticket_stock_requested;
mod ticket_stock_reversal_requested;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::usecases::movement::post_ticket_stock::PostTicketStockUseCase;
use crate::application::usecases::movement::register_input_purchase_entries::RegisterInputPurchaseEntriesUseCase;
use crate::application::usecases::movement::register_purchase_transfer::RegisterPurchaseTransferUseCase;
use crate::application::usecases::movement::reverse_ticket_stock::ReverseTicketStockUseCase;
use crate::infra::database::{PgHarvestRepository, PgMovementRepository, PgProductRepository};

pub(crate) fn subscribers(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let movements = Arc::new(PgMovementRepository::new(pool.clone()));
    let products = Arc::new(PgProductRepository::new(pool.clone()));
    let harvests = Arc::new(PgHarvestRepository::new(pool));
    vec![
        Arc::new(ticket_stock_requested::TicketStockRequestedSubscriber::new(
            PostTicketStockUseCase::new(
                movements.clone(),
                products.clone(),
                harvests.clone(),
                partners.clone(),
            ),
        )),
        Arc::new(
            ticket_stock_reversal_requested::TicketStockReversalRequestedSubscriber::new(
                ReverseTicketStockUseCase::new(
                    movements.clone(),
                    products.clone(),
                    partners.clone(),
                ),
            ),
        ),
        Arc::new(purchase_registered::PurchaseRegisteredSubscriber::new(
            RegisterPurchaseTransferUseCase::new(
                movements.clone(),
                products.clone(),
                harvests,
                partners,
            ),
        )),
        Arc::new(
            input_purchase_registered::InputPurchaseRegisteredSubscriber::new(
                RegisterInputPurchaseEntriesUseCase::new(movements, products),
            ),
        ),
    ]
}
