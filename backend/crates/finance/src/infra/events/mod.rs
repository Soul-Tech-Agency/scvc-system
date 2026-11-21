mod movement_registered;
mod purchase_rejected;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::FinancePorts;
use crate::application::usecases::movement::apply::{ApplyMovementUseCase, MovementRepositories};
use crate::application::usecases::movement::reject_purchase::RejectPurchaseUseCase;
use crate::infra::database::{
    PgBoardPriceRepository, PgCategoryRepository, PgInputPurchaseRepository, PgOperationWriter,
    PgPurchaseRepository, PgSaleRepository, PgSettingsRepository, PgTitleRepository,
    PgWithdrawalRepository,
};

pub(crate) fn subscribers(pool: PgPool, ports: FinancePorts) -> Vec<Arc<dyn EventSubscriber>> {
    let repositories = MovementRepositories {
        writer: Arc::new(PgOperationWriter::new(pool.clone())),
        purchases: Arc::new(PgPurchaseRepository::new(pool.clone())),
        sales: Arc::new(PgSaleRepository::new(pool.clone())),
        withdrawals: Arc::new(PgWithdrawalRepository::new(pool.clone())),
        input_purchases: Arc::new(PgInputPurchaseRepository::new(pool.clone())),
        titles: Arc::new(PgTitleRepository::new(pool.clone())),
        board_prices: Arc::new(PgBoardPriceRepository::new(pool.clone())),
        settings: Arc::new(PgSettingsRepository::new(pool.clone())),
        categories: Arc::new(PgCategoryRepository::new(pool)),
    };
    let reject = RejectPurchaseUseCase::new(
        repositories.purchases.clone(),
        repositories.titles.clone(),
        repositories.writer.clone(),
    );
    vec![
        Arc::new(movement_registered::MovementRegisteredSubscriber::new(
            ApplyMovementUseCase::new(repositories, ports),
        )),
        Arc::new(purchase_rejected::PurchaseRejectedSubscriber::new(reject)),
    ]
}
