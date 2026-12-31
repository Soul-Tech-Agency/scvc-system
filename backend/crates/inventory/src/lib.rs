mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::board_price_directory::{BoardPriceDirectory, BoardPriceInEffect};
pub use application::ports::closed_months::ClosedMonths;
pub use application::ports::company_directory::CompanyDirectory;
pub use application::ports::company_link_directory::{CompanyLinkDirectory, CompanyLinkSummary};
pub use application::ports::exit_ticket_directory::{ExitTicket, ExitTicketDirectory};
pub use application::ports::harvest_closing_directory::HarvestClosingDirectory;
pub use application::ports::membership_directory::MembershipDirectory;
pub use application::ports::partner_directory::PartnerDirectory;
pub use application::ports::sale_directory::{MovedSales, SaleContract, SaleDirectory};
pub use application::ports::shareholder_directory::ShareholderDirectory;
pub use application::ports::stock_change_directory::{
    STOCK_CHANGE_ACTIONS, StockChange, StockChangeDirectory,
};
pub use application::ports::ticket_codes::TicketCodes;
pub use application::ports::ticket_undo_check::TicketUndoCheck;
pub use application::ports::undo_check::{
    InputPurchaseHold, UnappliedCharge, UndoAccounts, UndoCheck, UndoneInputPurchase,
    UndoneOperations,
};
pub use application::ports::user_directory::UserDirectory;
pub use application::queries::balance::{BalanceKey, GrainBalanceSummary, PartnerBalanceSummary};
pub use application::queries::harvest::HarvestSummary;
pub use application::queries::manual_exit::ManualExitSummary;
pub use application::queries::product::{ProductSummary, RecordedProduct};
pub use application::usecases::movement::old_exits::OldExitDirectories;
pub use application::usecases::movement::register::BatchLimits;
pub use enterprise::outbound_harvest::OutboundHarvest;
pub use enterprise::stock_policy::{application_required_in, grain_ticket_may_go_negative};
pub use infra::database::covered_tickets::CoveredTickets;
pub use infra::database::export::export_company;
pub use infra::database::queries::{
    find_balances, find_entry_harvest_at, find_grain_balances, find_harvests, find_harvests_on,
    find_manual_exits, find_manual_exits_by_ids, find_moved_balances, find_negative_grain_balances,
    find_negative_partner_balances, find_products, find_recorded_products,
    find_used_outside_fields, has_partner_balance, hold_manual_exit, search_product_ids,
};
pub use infra::database::undo_guard::UndoGuard;
pub use infra::database::write_idempotency::sweep_write_idempotency;
pub use infra::events::{subscribers, subscribers_with};
pub use infra::http::{
    ApiDoc, GrainDebtDirectories, grain_merchant_balances_router, old_exits_router,
    residue_settings_router, router,
};

pub use infra::database::dashboard_queries::{
    CurrentHarvestSeason, GrainStockSummary, StockOwner, ThirdPartyGrainSummary,
    count_negative_partner_balances, find_company_products, find_current_harvests,
    find_grain_products, find_grain_stock, find_harvest_ids_of_crop, find_harvests_by_crop,
    find_losses_by_month, find_own_stock_by_month, find_reversed_movements, find_third_party_grain,
    find_third_party_stock_by_month, sum_stock_by_product,
};

pub const PERMISSIONS: &[&str] = &[
    "product:create",
    "product:read",
    "product:update",
    "product:delete",
    "harvest:create",
    "harvest:read",
    "harvest:update",
    "harvest:delete",
    "movement:create",
    "movement:read",
    "stock_entry_exit:create",
    "stock_balance:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub const RESIDUE_SETTINGS_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;

    use super::*;

    #[test]
    fn exports_exactly_the_permissions_the_module_doc_lists() {
        assert_eq!(
            PERMISSIONS,
            [
                "product:create",
                "product:read",
                "product:update",
                "product:delete",
                "harvest:create",
                "harvest:read",
                "harvest:update",
                "harvest:delete",
                "movement:create",
                "movement:read",
                "stock_entry_exit:create",
                "stock_balance:read",
            ]
        );
    }

    #[test]
    fn every_exported_permission_is_valid_in_its_own_catalog() {
        for permission in PERMISSIONS {
            assert!(
                Permission::new(permission, PERMISSIONS).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn the_residue_settings_serve_only_grain_merchants() {
        assert_eq!(RESIDUE_SETTINGS_COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[test]
    fn serves_both_company_kinds() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }
}
