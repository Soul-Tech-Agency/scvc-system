mod at_grain_merchants;
mod entry_reversal;
mod grain_debt;
#[cfg(test)]
mod grain_debt_retry_tests;
mod harvest;
mod movement;
#[cfg(test)]
mod movement_retry_tests;
mod movements_at_grain_merchants;
mod old_exits;
mod product;
mod residue_report;
mod residue_setting;
mod stock_balance;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::board_price_directory::BoardPriceDirectory;
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::company_link_directory::CompanyLinkDirectory;
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::sale_directory::SaleDirectory;
use crate::application::ports::shareholder_directory::ShareholderDirectory;
use crate::application::ports::stock_change_directory::StockChangeDirectory;
use crate::application::ports::ticket_codes::TicketCodes;
use crate::application::ports::ticket_undo_check::TicketUndoCheck;
use crate::application::ports::user_directory::UserDirectory;
use crate::application::repositories::traits::grain_debt_repository::GrainDebtRepository;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::MovementRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::residue_setting_repository::ResidueSettingRepository;
use crate::application::repositories::traits::stock_balance_repository::StockBalanceRepository;
use crate::application::usecases::grain_debt::charge::ChargeGrainDebtUseCase;
use crate::application::usecases::grain_debt::history::GrainDebtHistoryUseCase;
use crate::application::usecases::grain_debt::list::ListGrainDebtsUseCase;
use crate::application::usecases::grain_debt::offset::OffsetGrainDebtUseCase;
use crate::application::usecases::grain_debt::reverse_waiver::ReverseGrainDebtWaiverUseCase;
use crate::application::usecases::grain_debt::summary::GrainDebtSummaryUseCase;
use crate::application::usecases::grain_debt::waive::{ActionNames, WaiveGrainDebtUseCase};
use crate::application::usecases::harvest::costs::HarvestCostsUseCase;
use crate::application::usecases::harvest::get::GetHarvestUseCase;
use crate::application::usecases::harvest::list::ListHarvestsUseCase;
use crate::application::usecases::harvest::purge::PurgeHarvestUseCase;
use crate::application::usecases::harvest::register::RegisterHarvestUseCase;
use crate::application::usecases::harvest::remove::RemoveHarvestUseCase;
use crate::application::usecases::harvest::update::UpdateHarvestUseCase;
use crate::application::usecases::movement::accept_entry_reversal::AcceptEntryReversalUseCase;
use crate::application::usecases::movement::at_grain_merchants::ExitsAtGrainMerchantsUseCase;
use crate::application::usecases::movement::changes::ListStockChangesUseCase;
use crate::application::usecases::movement::get::GetMovementUseCase;
use crate::application::usecases::movement::list::ListMovementsUseCase;
use crate::application::usecases::movement::old_exits::{ListOldExitsUseCase, OldExitDirectories};
use crate::application::usecases::movement::register::{BatchLimits, RegisterMovementUseCase};
use crate::application::usecases::movement::reverse::ReverseMovementUseCase;
use crate::application::usecases::product::get::GetProductUseCase;
use crate::application::usecases::product::list::ListProductsUseCase;
use crate::application::usecases::product::purge::PurgeProductUseCase;
use crate::application::usecases::product::register::RegisterProductUseCase;
use crate::application::usecases::product::remove::RemoveProductUseCase;
use crate::application::usecases::product::update::UpdateProductUseCase;
use crate::application::usecases::residue_setting::get::GetResidueSettingsUseCase;
use crate::application::usecases::residue_setting::report::ResidueReportUseCase;
use crate::application::usecases::residue_setting::update::UpdateResidueSettingsUseCase;
use crate::application::usecases::stock_balance::at_grain_merchants::BalancesAtGrainMerchantsUseCase;
use crate::application::usecases::stock_balance::dismiss_negative::DismissNegativeBalancesUseCase;
use crate::application::usecases::stock_balance::list::ListStockBalancesUseCase;
use crate::infra::database::covered_tickets::CoveredTickets;
use crate::infra::database::grain_debt_repository::PgGrainDebtRepository;
use crate::infra::database::harvest_repository::PgHarvestRepository;
use crate::infra::database::movement_repository::PgMovementRepository;
use crate::infra::database::old_exit_repository::PgOldExitRepository;
use crate::infra::database::owner_exit_repository::PgOwnerExitRepository;
use crate::infra::database::product_repository::PgProductRepository;
use crate::infra::database::residue_setting_repository::PgResidueSettingRepository;
use crate::infra::database::stock_balance_repository::PgStockBalanceRepository;
use crate::infra::database::undo_guard::UndoGuard;

struct UseCases {
    register_product: RegisterProductUseCase,
    list_products: ListProductsUseCase,
    get_product: GetProductUseCase,
    update_product: UpdateProductUseCase,
    remove_product: RemoveProductUseCase,
    purge_product: PurgeProductUseCase,
    register_harvest: RegisterHarvestUseCase,
    list_harvests: ListHarvestsUseCase,
    get_harvest: GetHarvestUseCase,
    update_harvest: UpdateHarvestUseCase,
    remove_harvest: RemoveHarvestUseCase,
    purge_harvest: PurgeHarvestUseCase,
    harvest_costs: HarvestCostsUseCase,
    register_movement: RegisterMovementUseCase,
    list_movements: ListMovementsUseCase,
    get_movement: GetMovementUseCase,
    list_stock_changes: ListStockChangesUseCase,
    reverse_movement: ReverseMovementUseCase,
    accept_entry_reversal: AcceptEntryReversalUseCase,
    list_stock_balances: ListStockBalancesUseCase,
    dismiss_negative_balances: DismissNegativeBalancesUseCase,
    list_grain_debts: ListGrainDebtsUseCase,
    grain_debt_summary: GrainDebtSummaryUseCase,
    grain_debt_history: GrainDebtHistoryUseCase,
    charge_grain_debt: ChargeGrainDebtUseCase,
    offset_grain_debt: OffsetGrainDebtUseCase,
    waive_grain_debt: WaiveGrainDebtUseCase,
    reverse_grain_debt_waiver: ReverseGrainDebtWaiverUseCase,
}

pub struct GrainDebtDirectories {
    pub shareholders: Arc<dyn ShareholderDirectory>,
    pub sales: Arc<dyn SaleDirectory>,
    pub users: Arc<dyn UserDirectory>,
    pub board_prices: Arc<dyn BoardPriceDirectory>,
}

type InventoryState = axum::extract::State<Arc<UseCases>>;

#[allow(clippy::too_many_arguments)]
pub fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    memberships: Arc<dyn MembershipDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
    covered_tickets: Arc<dyn CoveredTickets>,
    undo_guard: Arc<dyn UndoGuard>,
    closed_months: Arc<dyn ClosedMonths>,
    limits: BatchLimits,
    grain_debts: GrainDebtDirectories,
    stock_changes: Arc<dyn StockChangeDirectory>,
    ticket_undo: Arc<dyn TicketUndoCheck>,
) -> Router {
    let products: Arc<dyn ProductRepository> = Arc::new(PgProductRepository::new(pool.clone()));
    let harvests: Arc<dyn HarvestRepository> = Arc::new(PgHarvestRepository::new(pool.clone()));
    let movements: Arc<dyn MovementRepository> = Arc::new(
        PgMovementRepository::new(pool.clone(), closed_months.clone())
            .with_covered_tickets(covered_tickets)
            .with_undo_guard(undo_guard.clone()),
    );
    let balances: Arc<dyn StockBalanceRepository> =
        Arc::new(PgStockBalanceRepository::new(pool.clone()));
    let debts: Arc<dyn GrainDebtRepository> =
        Arc::new(PgGrainDebtRepository::new(pool, closed_months.clone()));

    let names = ActionNames {
        products: products.clone(),
        harvests: harvests.clone(),
        partners: partners.clone(),
        users: grain_debts.users.clone(),
    };

    let usecases = UseCases {
        register_product: RegisterProductUseCase::new(products.clone()),
        list_products: ListProductsUseCase::new(products.clone()),
        get_product: GetProductUseCase::new(products.clone()),
        update_product: UpdateProductUseCase::new(products.clone()),
        remove_product: RemoveProductUseCase::new(products.clone()),
        purge_product: PurgeProductUseCase::new(products.clone()),
        register_harvest: RegisterHarvestUseCase::new(harvests.clone()),
        list_harvests: ListHarvestsUseCase::new(harvests.clone()),
        get_harvest: GetHarvestUseCase::new(harvests.clone()),
        update_harvest: UpdateHarvestUseCase::new(harvests.clone()),
        remove_harvest: RemoveHarvestUseCase::new(harvests.clone()),
        purge_harvest: PurgeHarvestUseCase::new(harvests.clone()),
        harvest_costs: HarvestCostsUseCase::new(
            harvests.clone(),
            movements.clone(),
            products.clone(),
        ),
        register_movement: RegisterMovementUseCase::new(
            movements.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            memberships,
            companies.clone(),
            harvest_closings.clone(),
        )
        .with_limits(limits),
        list_movements: ListMovementsUseCase::new(
            movements.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            companies.clone(),
        ),
        get_movement: GetMovementUseCase::new(
            movements.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            companies,
        ),
        list_stock_changes: ListStockChangesUseCase::new(
            stock_changes,
            products.clone(),
            grain_debts.users.clone(),
        ),
        waive_grain_debt: WaiveGrainDebtUseCase::new(
            debts.clone(),
            grain_debts.board_prices.clone(),
            names.clone(),
        ),
        reverse_grain_debt_waiver: ReverseGrainDebtWaiverUseCase::new(
            debts.clone(),
            movements.clone(),
            names,
        ),
        accept_entry_reversal: AcceptEntryReversalUseCase::new(
            movements.clone(),
            balances.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            harvest_closings.clone(),
            closed_months,
            ticket_undo,
        ),
        reverse_movement: ReverseMovementUseCase::new(
            movements,
            products.clone(),
            harvests.clone(),
            partners.clone(),
            harvest_closings.clone(),
            undo_guard,
        ),
        list_stock_balances: ListStockBalancesUseCase::new(
            balances.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            harvest_closings.clone(),
        ),
        dismiss_negative_balances: DismissNegativeBalancesUseCase::new(balances, harvest_closings),
        list_grain_debts: ListGrainDebtsUseCase::new(
            debts.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            grain_debts.shareholders,
        ),
        grain_debt_summary: GrainDebtSummaryUseCase::new(
            debts.clone(),
            products.clone(),
            harvests.clone(),
        ),
        grain_debt_history: GrainDebtHistoryUseCase::new(
            debts.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            grain_debts.users.clone(),
            grain_debts.sales,
        ),
        offset_grain_debt: OffsetGrainDebtUseCase::new(
            debts.clone(),
            products.clone(),
            harvests.clone(),
            partners.clone(),
            grain_debts.users.clone(),
        ),
        charge_grain_debt: ChargeGrainDebtUseCase::new(
            debts,
            products,
            harvests,
            partners,
            grain_debts.board_prices,
            grain_debts.users,
        ),
    };

    Router::new()
        .route("/products", post(product::register).get(product::list))
        .route(
            "/products/{id}",
            get(product::get)
                .patch(product::update)
                .delete(product::remove),
        )
        .route("/products/{id}/purge", post(product::purge))
        .route("/harvests", post(harvest::register).get(harvest::list))
        .route(
            "/harvests/{id}",
            get(harvest::get)
                .patch(harvest::update)
                .delete(harvest::remove),
        )
        .route("/harvests/{id}/purge", post(harvest::purge))
        .route("/harvests/{id}/costs", get(harvest::costs))
        .route("/movements", post(movement::register).get(movement::list))
        .route("/movements/batch", post(movement::register_batch))
        .route("/movements/batch/preview", post(movement::preview_batch))
        .route("/movements/changes", get(movement::changes))
        .route("/movements/{id}", get(movement::get))
        .route("/movements/{id}/reverse", post(movement::reverse))
        .route(
            "/movements/{id}/reversal-preview",
            get(entry_reversal::preview),
        )
        .route(
            "/movements/{id}/reversal-acceptance",
            post(entry_reversal::accept),
        )
        .route("/stock-balances", get(stock_balance::list))
        .route(
            "/stock-balances/dismiss-negative",
            post(stock_balance::dismiss_negative),
        )
        .route("/grain-debts", get(grain_debt::list))
        .route("/grain-debts/summary", get(grain_debt::summary))
        .route("/grain-debts/history", get(grain_debt::history))
        .route("/grain-debts/charge", post(grain_debt::charge))
        .route("/grain-debts/offset", post(grain_debt::offset))
        .route("/grain-debts/waive", post(grain_debt::waive))
        .route(
            "/grain-debts/waivers/{action_id}/reverse",
            post(grain_debt::reverse_waiver),
        )
        .with_state(Arc::new(usecases))
}

pub fn residue_settings_router(pool: PgPool) -> Router {
    let products: Arc<dyn ProductRepository> = Arc::new(PgProductRepository::new(pool.clone()));
    let settings: Arc<dyn ResidueSettingRepository> =
        Arc::new(PgResidueSettingRepository::new(pool));
    Router::new()
        .route(
            "/residue-settings",
            get(residue_setting::get).put(residue_setting::update),
        )
        .route("/residue-report", get(residue_report::get))
        .with_state(Arc::new(residue_setting::ResidueSettingUseCases {
            get: GetResidueSettingsUseCase::new(settings.clone(), products.clone()),
            update: UpdateResidueSettingsUseCase::new(settings.clone(), products),
            report: ResidueReportUseCase::new(settings),
        }))
}

/// #175. Apart from `router` because only a grain merchant has it.
pub fn old_exits_router(pool: PgPool, directories: OldExitDirectories) -> Router {
    Router::new()
        .route("/movements/old-exits", get(old_exits::list))
        .with_state(Arc::new(ListOldExitsUseCase::new(
            Arc::new(PgOldExitRepository::new(pool.clone())),
            Arc::new(PgProductRepository::new(pool.clone())),
            Arc::new(PgHarvestRepository::new(pool)),
            directories,
        )))
}

/// Apart from `router` because they are the only routes that read another company through a link.
pub fn grain_merchant_balances_router(
    pool: PgPool,
    memberships: Arc<dyn MembershipDirectory>,
    company_links: Arc<dyn CompanyLinkDirectory>,
    ticket_codes: Arc<dyn TicketCodes>,
) -> Router {
    let exits: Router = Router::new()
        .route(
            "/movements/at-grain-merchants",
            get(movements_at_grain_merchants::list),
        )
        .with_state(Arc::new(ExitsAtGrainMerchantsUseCase::new(
            Arc::new(PgOwnerExitRepository::new(pool.clone())),
            memberships.clone(),
            company_links.clone(),
            ticket_codes,
        )));
    Router::new()
        .route(
            "/stock-balances/at-grain-merchants",
            get(at_grain_merchants::list),
        )
        .with_state(Arc::new(BalancesAtGrainMerchantsUseCase::new(
            Arc::new(PgHarvestRepository::new(pool.clone())),
            Arc::new(PgStockBalanceRepository::new(pool)),
            memberships,
            company_links,
        )))
        .merge(exits)
}

#[derive(OpenApi)]
#[openapi(
    paths(
        product::register,
        product::list,
        product::get,
        product::update,
        product::remove,
        product::purge,
        harvest::register,
        harvest::list,
        harvest::get,
        harvest::update,
        harvest::remove,
        harvest::purge,
        harvest::costs,
        movement::register,
        movement::register_batch,
        movement::preview_batch,
        movement::list,
        movement::changes,
        movements_at_grain_merchants::list,
        old_exits::list,
        movement::get,
        movement::reverse,
        entry_reversal::preview,
        entry_reversal::accept,
        stock_balance::list,
        stock_balance::dismiss_negative,
        at_grain_merchants::list,
        grain_debt::list,
        grain_debt::summary,
        grain_debt::history,
        grain_debt::charge,
        grain_debt::offset,
        grain_debt::waive,
        grain_debt::reverse_waiver,
        residue_setting::get,
        residue_setting::update,
        residue_report::get,
    ),
    components(schemas(
        shared_kernel::value_objects::MovementKind,
        shared_kernel::value_objects::TransferPurpose,
        product::RegisterProductBody,
        product::UpdateProductBody,
        product::ProductData,
        product::ProductBody,
        product::ProductListBody,
        harvest::RegisterHarvestBody,
        harvest::UpdateHarvestBody,
        harvest::HarvestData,
        harvest::HarvestBody,
        harvest::HarvestListBody,
        harvest::HarvestCostItemData,
        harvest::HarvestCostsData,
        harvest::HarvestCostsBody,
        movement::MovementOriginData,
        movement::AdjustmentDirectionData,
        movement::MovementLineBody,
        movement::RegisterMovementBody,
        movement::MovementLineData,
        movement::MovementData,
        movement::MovementBody,
        movement::NegativeBalanceData,
        movement::RegisteredMovementBody,
        movement::MovementBatchBody,
        movement::BatchNegativeBalanceData,
        movement::RegisteredMovementsBody,
        movement::PreviewBalanceData,
        movement::PreviewTakenData,
        movement::ReversalScopeData,
        movement::ReverseMovementBody,
        movement::MovementBatchPreviewData,
        movement::MovementBatchPreviewBody,
        movement::MovementListBody,
        movement::StockChangeData,
        movement::StockChangeListBody,
        movements_at_grain_merchants::GrainMerchantExitsStatusData,
        movements_at_grain_merchants::GrainMerchantExitData,
        movements_at_grain_merchants::GrainMerchantExitTotalData,
        movements_at_grain_merchants::GrainMerchantExitsData,
        movements_at_grain_merchants::GrainMerchantExitsBody,
        old_exits::OldExitPortionData,
        old_exits::OldExitData,
        old_exits::OldExitKeptReasonData,
        old_exits::OldExitContractData,
        old_exits::KeptOldExitData,
        old_exits::OldExitBalanceData,
        old_exits::OldExitClosingData,
        old_exits::OldExitsData,
        old_exits::OldExitsBody,
        entry_reversal::EntryReversalUseKindData,
        entry_reversal::EntryReversalUseData,
        entry_reversal::EntryReversalBlockerKindData,
        entry_reversal::EntryReversalBlockerData,
        entry_reversal::EntryReversalPreviewData,
        entry_reversal::EntryReversalPreviewBody,
        entry_reversal::AcceptEntryReversalBody,
        stock_balance::StockBalanceData,
        stock_balance::StockBalanceListBody,
        stock_balance::SeenBalanceBody,
        stock_balance::DismissNegativeBalancesBody,
        stock_balance::NegativeBalanceDismissalData,
        stock_balance::NegativeBalanceDismissalBody,
        at_grain_merchants::GrainMerchantBalanceStatusData,
        at_grain_merchants::GrainMerchantSideData,
        at_grain_merchants::GrainMerchantHarvestData,
        at_grain_merchants::GrainMerchantBalanceData,
        at_grain_merchants::GrainMerchantBalancesData,
        at_grain_merchants::GrainMerchantBalancesBody,
        grain_debt::GrainDebtStatusData,
        grain_debt::GrainDebtActionsData,
        grain_debt::GrainDebtOffsetSourceData,
        grain_debt::OffsetGrainDebtBody,
        grain_debt::WaiveGrainDebtBody,
        grain_debt::ReverseGrainDebtWaiverBody,
        grain_debt::GrainDebtData,
        grain_debt::GrainDebtListBody,
        grain_debt::GrainDebtSummaryData,
        grain_debt::GrainDebtSummaryBody,
        grain_debt::GrainDebtHistoryActionData,
        grain_debt::GrainDebtHistorySourceData,
        grain_debt::GrainDebtReversedData,
        grain_debt::GrainDebtHistoryEntryData,
        grain_debt::GrainDebtHistoryBody,
        grain_debt::ChargeGrainDebtBody,
        grain_debt::GrainDebtActionBody,
        residue_setting::ResidueSettingItemBody,
        residue_setting::ResidueSettingData,
        residue_setting::ResidueSettingListBody,
        residue_report::ResidueReportProductData,
        residue_report::ResidueReportData,
        residue_report::ResidueReportBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "inventory", description = "Products, harvests, stock movements, and balances"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode};
    use serde_json::{Value, json};
    use shared_kernel::value_objects::{IMPLIED_PERMISSIONS, effective_codes};
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::board_price_directory::FakeBoardPriceDirectory;
    use crate::application::ports::fakes::closed_months::FakeClosedMonths;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::exit_ticket_directory::FakeExitTicketDirectory;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::sale_directory::{FakeSale, FakeSaleDirectory};
    use crate::application::ports::fakes::shareholder_directory::FakeShareholderDirectory;
    use crate::application::ports::fakes::stock_change_directory::FakeStockChangeDirectory;
    use crate::application::ports::fakes::ticket_undo_check::FakeTicketUndoCheck;
    use crate::application::ports::fakes::undo_check::FakeUndoCheck;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::ports::undo_check::UndoneInputPurchase;
    use crate::application::usecases::fixtures::inbox;
    use crate::enterprise::value_objects::grain_debt_reason::FORGOTTEN_REASON;
    use crate::infra::database::covered_tickets::fakes::FakeCoveredTickets;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn grain_debt_directories() -> GrainDebtDirectories {
        GrainDebtDirectories {
            shareholders: Arc::new(FakeShareholderDirectory::default()),
            sales: Arc::new(FakeSaleDirectory::default()),
            users: Arc::new(FakeUserDirectory::default()),
            board_prices: Arc::new(FakeBoardPriceDirectory::default()),
        }
    }

    struct Api {
        router: Router,
        company_id: Uuid,
        user_id: Uuid,
        joao: Uuid,
    }

    async fn api(pool: &PgPool) -> Api {
        api_with(pool, Arc::new(FakeClosedMonths::default())).await
    }

    impl Api {
        /// The same company, with this harvest closed.
        fn closing(self, pool: &PgPool, harvest_id: Uuid) -> Self {
            let partners =
                FakePartnerDirectory::default().with(self.company_id, self.joao, "João da Silva");
            let closings =
                FakeHarvestClosingDirectory::default().closed(self.company_id, harvest_id);
            self.reading(pool, partners, closings, FakeUndoCheck::default())
        }

        /// The same company, with the finance keeping this undo of an input purchase.
        fn keeping(self, pool: &PgPool, undone: UndoneInputPurchase) -> Self {
            let actor = Actor::user(None, self.user_id, self.company_id, true, BTreeSet::new());
            self.reading(
                pool,
                FakePartnerDirectory::default(),
                FakeHarvestClosingDirectory::default(),
                FakeUndoCheck::keeping(&actor, undone),
            )
        }

        /// The same company, after João was purged.
        fn without_joao(self, pool: &PgPool) -> Self {
            self.reading(
                pool,
                FakePartnerDirectory::default(),
                FakeHarvestClosingDirectory::default(),
                FakeUndoCheck::default(),
            )
        }

        fn reading(
            self,
            pool: &PgPool,
            partners: FakePartnerDirectory,
            closings: FakeHarvestClosingDirectory,
            undo_check: FakeUndoCheck,
        ) -> Self {
            Api {
                router: router(
                    pool.clone(),
                    Arc::new(partners),
                    Arc::new(FakeMembershipDirectory::default()),
                    Arc::new(FakeCompanyDirectory::default()),
                    Arc::new(closings),
                    Arc::new(FakeCoveredTickets::default()),
                    Arc::new(undo_check),
                    Arc::new(FakeClosedMonths::default()),
                    BatchLimits::default(),
                    grain_debt_directories(),
                    Arc::new(FakeStockChangeDirectory::default()),
                    Arc::new(FakeTicketUndoCheck::default()),
                ),
                ..self
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn est_p6_only_a_withdrawal_typed_in_a_closed_harvest_is_refused_alone_and_in_a_batch(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let harvest = api
            .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
            .await;
        let entry = |harvest_id: Value| json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "harvest_id": harvest_id, "quantity": 1_000 }] });
        let inside = json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [{ "product_id": soybean["id"], "owner_id": api.joao, "harvest_id": harvest["id"], "quantity": 1_000 }] });
        let batch = json!({ "movements": [entry(Value::Null), inside] });
        let api = api.closing(&pool, harvest["id"].as_str().unwrap().parse().unwrap());
        let refusal = |index: Option<u64>| {
            let mut error = json!({
                "code": "harvest_closing_in_force",
                "message": "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de registrar este movimento.",
                "harvest_id": harvest["id"],
            });
            if let Some(index) = index {
                error["index"] = json!(index);
            }
            error
        };

        for (uri, body, index) in [
            ("/movements", inside.clone(), None),
            ("/movements/batch", batch.clone(), Some(1)),
            ("/movements/batch/preview", batch, Some(1)),
        ] {
            let (status, answer) = api.owner(Method::POST, uri, Some(body)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri} {answer}");
            assert_eq!(answer["error"], refusal(index), "{uri}");
        }
        let (_, movements) = api.owner(Method::GET, "/movements", None).await;
        assert_eq!(movements["meta"]["total"], 0);

        api.created("/movements", entry(harvest["id"].clone()))
            .await;
    }

    async fn api_with(pool: &PgPool, closed_months: Arc<dyn ClosedMonths>) -> Api {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let joao = Uuid::now_v7();
        Api {
            router: router(
                pool.clone(),
                Arc::new(FakePartnerDirectory::default().with(company_id, joao, "João da Silva")),
                Arc::new(FakeMembershipDirectory::default()),
                Arc::new(FakeCompanyDirectory::default()),
                Arc::new(FakeHarvestClosingDirectory::default()),
                Arc::new(FakeCoveredTickets::default()),
                Arc::new(FakeUndoCheck::default()),
                closed_months,
                BatchLimits::default(),
                grain_debt_directories(),
                Arc::new(FakeStockChangeDirectory::default()),
                Arc::new(FakeTicketUndoCheck::default()),
            ),
            company_id,
            user_id: Uuid::now_v7(),
            joao,
        }
    }

    impl Api {
        async fn call(
            &self,
            granted: Option<&[&str]>,
            method: Method,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json")
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap();
            let extensions = request.extensions_mut();
            extensions.insert(Caller::new(None, CallerKind::User(self.user_id)));
            extensions.insert(Actor::user(
                None,
                self.user_id,
                self.company_id,
                granted.is_none(),
                granted
                    .unwrap_or_default()
                    .iter()
                    .map(|permission| permission.to_string())
                    .collect::<BTreeSet<_>>(),
            ));
            let response = self.router.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn owner(
            &self,
            method: Method,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            self.call(None, method, uri, body).await
        }

        async fn call_as(
            &self,
            actor: Actor,
            method: Method,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json")
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap();
            let extensions = request.extensions_mut();
            extensions.insert(actor.caller().clone());
            extensions.insert(actor);
            let response = self.router.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        }

        async fn seeded_debt(&self, pool: &PgPool, own: i64, owed: i64) -> (Uuid, Uuid) {
            let soybean = self
                .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
                .await;
            let harvest = self
                .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
                .await;
            let product_id: Uuid = soybean["id"].as_str().unwrap().parse().unwrap();
            let harvest_id: Uuid = harvest["id"].as_str().unwrap().parse().unwrap();
            for (owner_id, quantity) in [(Some(self.joao), -owed), (None, own)] {
                sqlx::query(
                    "INSERT INTO inventory.stock_balances
                       (company_id, product_id, owner_id, harvest_id, quantity, value)
                     VALUES ($1, $2, $3, $4, $5, 0)",
                )
                .bind(self.company_id)
                .bind(product_id)
                .bind(owner_id)
                .bind(harvest_id)
                .bind(quantity)
                .execute(pool)
                .await
                .unwrap();
            }
            (product_id, harvest_id)
        }

        async fn created(&self, uri: &str, body: Value) -> Value {
            let (status, body) = self.owner(Method::POST, uri, Some(body)).await;
            assert_eq!(status, StatusCode::CREATED, "{body}");
            body["data"].clone()
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_cost_takes_up_to_one_hundred_billion_reais(pool: PgPool) {
        let api = api(&pool).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let cap: i64 = 10_000_000_000_000;
        let entry = |cost: i64| json!({ "kind": "entry", "lines": [{ "product_id": diesel["id"], "quantity": 1_000, "cost": cost }] });

        let (status, above) = api
            .owner(Method::POST, "/movements", Some(entry(cap + 1)))
            .await;
        let entered = api.created("/movements", entry(cap)).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            above["error"],
            json!({ "code": "invalid", "message": "Informe um valor de até R$ 100.000.000.000,00.", "field": "lines.0.cost" })
        );
        assert_eq!(entered["lines"][0]["cost"], cap);
    }

    #[sqlx::test(migrations = false)]
    async fn the_main_flow_keeps_the_balance_the_average_cost_and_the_harvest_costs(pool: PgPool) {
        let api = api(&pool).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let harvest = api
            .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
            .await;
        for (quantity, cost) in [(2_000_000, 1_200_000), (1_000_000, 630_000)] {
            api.created(
                "/movements",
                json!({ "kind": "entry", "lines": [{ "product_id": diesel["id"], "quantity": quantity, "cost": cost }] }),
            )
            .await;
        }

        let exit = api
            .created(
                "/movements",
                json!({
                    "kind": "exit",
                    "used_in_harvest_id": harvest["id"],
                    "lines": [{ "product_id": diesel["id"], "quantity": 1_200_000 }]
                }),
            )
            .await;
        let (status, balances) = api.owner(Method::GET, "/stock-balances", None).await;
        let (_, costs) = api
            .owner(
                Method::GET,
                &format!("/harvests/{}/costs", harvest["id"].as_str().unwrap()),
                None,
            )
            .await;

        assert_eq!(exit["lines"][0]["cost"], -732_000);
        assert_eq!(exit["lines"][0]["product_name"], "Diesel S10");
        assert_eq!(exit["used_in_harvest_name"], "Soja 2025/26");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(balances["meta"]["total"], 1);
        assert_eq!(balances["data"][0]["quantity"], 1_800_000);
        assert_eq!(balances["data"][0]["value"], 1_098_000);
        assert_eq!(balances["data"][0]["average_cost"], 610);
        assert_eq!(balances["data"][0]["unit"], "liter");
        assert!(balances["data"][0]["owner_name"].is_null());
        assert_eq!(costs["data"]["total"], 732_000);
        assert_eq!(costs["data"]["items"][0]["product_name"], "Diesel S10");
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"MovementRegistered".to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_is_reversed_and_both_movements_tell_it(pool: PgPool) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": 1_000 }] }),
        )
        .await;
        let sale = api
            .created(
                "/movements",
                json!({
                    "kind": "transfer",
                    "transfer_purpose": "sale",
                    "lines": [
                        { "product_id": soybean["id"], "quantity": 600 },
                        { "product_id": soybean["id"], "owner_id": api.joao, "quantity": 600 }
                    ]
                }),
            )
            .await;
        let id = sale["id"].as_str().unwrap();

        let (status, reversed) = api
            .owner(Method::POST, &format!("/movements/{id}/reverse"), None)
            .await;
        let reversal_id = reversed["data"]["reversed_by_id"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, reversal) = api
            .owner(Method::GET, &format!("/movements/{reversal_id}"), None)
            .await;
        let (again, error) = api
            .owner(Method::POST, &format!("/movements/{id}/reverse"), None)
            .await;
        let (_, joao) = api
            .owner(
                Method::GET,
                &format!("/stock-balances?owner_id={}&include_zero=true", api.joao),
                None,
            )
            .await;

        assert_eq!(sale["lines"][1]["owner_name"], "João da Silva");
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reversal["data"]["kind"], "reversal");
        assert_eq!(reversal["data"]["origin"], "reversal");
        assert_eq!(reversal["data"]["origin_id"], id);
        assert_eq!(again, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(error["error"]["code"], "movement_not_reversible");
        assert_eq!(joao["data"][0]["quantity"], 0);
        assert!(joao["data"][0]["average_cost"].is_null());
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_above_the_companys_balance_asks_about_its_grain_and_refuses_the_rest(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;

        for (product, code, message) in [
            (
                &soybean,
                "negative_balance_unconfirmed",
                "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo.",
            ),
            (
                &diesel,
                "insufficient_stock",
                "Saldo insuficiente no estoque da companhia.",
            ),
        ] {
            let (status, body) = api
                .owner(
                    Method::POST,
                    "/movements",
                    Some(json!({ "kind": "exit", "lines": [{ "product_id": product["id"], "quantity": 1 }] })),
                )
                .await;

            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(body["error"]["code"], code);
            assert_eq!(body["error"]["message"], message);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_companys_stock_below_zero_is_listed_only_to_the_company_and_takes_a_confirmed_exit(
        pool: PgPool,
    ) {
        let other = api(&pool).await;
        let api = api(&pool).await;
        let corn = api
            .created("/products", json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }))
            .await;
        let corn_id: Uuid = corn["id"].as_str().unwrap().parse().unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, NULL, NULL, -700, 0)",
        )
        .bind(api.company_id)
        .bind(corn_id)
        .execute(&pool)
        .await
        .unwrap();

        let path = "/stock-balances?negative=true&company_stock=true";
        let (status, own) = api.owner(Method::GET, path, None).await;
        let (_, elsewhere) = other.owner(Method::GET, path, None).await;
        let (confirmed, body) = api
            .owner(
                Method::POST,
                "/movements",
                Some(json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [{ "product_id": corn_id, "quantity": 1 }] })),
            )
            .await;
        let (_, after) = api.owner(Method::GET, path, None).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(own["meta"]["total"], 1);
        assert_eq!(own["data"][0]["owner_id"], json!(null));
        assert_eq!(own["data"][0]["quantity"], -700);
        assert_eq!(own["data"][0]["negative"], true);
        assert_eq!(own["data"][0]["value"], 0);
        assert_eq!(own["data"][0]["average_cost"], json!(null));
        assert_eq!(elsewhere["meta"]["total"], 0);
        assert_eq!(confirmed, StatusCode::CREATED, "{body}");
        assert_eq!(after["data"][0]["quantity"], -701);
    }

    #[sqlx::test(migrations = false)]
    async fn a_confirmed_withdrawal_leaves_the_producer_negative_and_only_his_company_sees_it(
        pool: PgPool,
    ) {
        let other = api(&pool).await;
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "owner_id": api.joao, "quantity": 1_000 }] }),
        )
        .await;
        let withdrawal = |confirm: Option<bool>| {
            let mut body = json!({ "kind": "exit", "lines": [{ "product_id": soybean["id"], "owner_id": api.joao, "quantity": 1_500 }] });
            if let Some(confirm) = confirm {
                body["confirm_negative_balance"] = json!(confirm);
            }
            body
        };

        let (unconfirmed, refused) = api
            .owner(Method::POST, "/movements", Some(withdrawal(None)))
            .await;
        let (declined, _) = api
            .owner(Method::POST, "/movements", Some(withdrawal(Some(false))))
            .await;
        let (status, registered) = api
            .owner(Method::POST, "/movements", Some(withdrawal(Some(true))))
            .await;
        let (_, listed) = api.owner(Method::GET, "/stock-balances", None).await;
        let (_, negative) = api
            .owner(
                Method::GET,
                "/stock-balances?negative=true&per_page=1",
                None,
            )
            .await;
        let (_, own) = api
            .owner(
                Method::GET,
                "/stock-balances?negative=true&company_stock=true",
                None,
            )
            .await;
        let (_, elsewhere) = other
            .owner(Method::GET, "/stock-balances?negative=true", None)
            .await;

        assert_eq!(unconfirmed, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(declined, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["code"], "negative_balance_unconfirmed");
        assert_eq!(
            refused["error"]["message"],
            "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo."
        );
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(
            registered["negative_balances"],
            json!([{ "product_id": soybean["id"], "owner_id": api.joao, "harvest_id": null, "quantity": -500 }])
        );
        assert_eq!(listed["meta"]["total"], 1);
        assert_eq!(listed["data"][0]["quantity"], -500);
        assert_eq!(listed["data"][0]["negative"], true);
        assert_eq!(negative["meta"]["total"], 1);
        assert_eq!(negative["data"][0]["owner_name"], "João da Silva");
        assert_eq!(own["meta"]["total"], 0);
        assert_eq!(elsewhere["meta"]["total"], 0);

        let (status, clerk) = api
            .call(
                Some(&["movement:create"]),
                Method::POST,
                "/movements",
                Some(withdrawal(Some(true))),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{clerk}");
        assert_eq!(
            clerk["negative_balances"],
            json!([{ "product_id": soybean["id"], "owner_id": api.joao, "harvest_id": null, "quantity": null }])
        );
        let (status, reader) = api
            .call(
                Some(&["movement:create", "stock_balance:read"]),
                Method::POST,
                "/movements",
                Some(withdrawal(Some(true))),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{reader}");
        assert_eq!(reader["negative_balances"][0]["quantity"], -3_500);
    }

    #[sqlx::test(migrations = false)]
    async fn a_dismissed_negative_balance_leaves_only_the_count_of_who_dismissed_it(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 1_000, 700).await;
        let counted = "/stock-balances?negative=true&exclude_closed_harvests=true&exclude_dismissed=true&per_page=1";
        let dismiss = "/stock-balances/dismiss-negative";
        let colleague = Actor::user(None, Uuid::now_v7(), api.company_id, true, BTreeSet::new());
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            api.company_id,
            BTreeSet::from(["stock_balance:read".to_string()]),
        );
        let body = |owner_id: Uuid, quantity: i64| {
            Some(json!({ "balances": [{
                "product_id": product_id,
                "owner_id": owner_id,
                "harvest_id": harvest_id,
                "quantity": quantity,
            }] }))
        };

        let (status, unseen) = api
            .owner(Method::POST, dismiss, body(Uuid::now_v7(), -700))
            .await;
        let (invalid, _) = api.owner(Method::POST, dismiss, body(api.joao, 700)).await;
        let (refused, _) = api
            .call_as(key, Method::POST, dismiss, body(api.joao, -700))
            .await;
        let (unknown, _) = api
            .owner(
                Method::POST,
                dismiss,
                Some(json!({ "balances": [], "user_id": Uuid::now_v7() })),
            )
            .await;
        let (_, dismissed) = api.owner(Method::POST, dismiss, body(api.joao, -700)).await;
        let (_, mine) = api.owner(Method::GET, counted, None).await;
        let (_, theirs) = api.call_as(colleague, Method::GET, counted, None).await;
        let (_, listed) = api
            .owner(Method::GET, "/stock-balances?negative=true", None)
            .await;

        assert_eq!(invalid, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused, StatusCode::FORBIDDEN);
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(unseen, json!({ "data": { "dismissed": 0 } }));
        assert_eq!(dismissed, json!({ "data": { "dismissed": 1 } }));
        assert_eq!(mine["meta"]["total"], 0);
        assert_eq!(theirs["meta"]["total"], 1);
        assert_eq!(listed["data"][0]["quantity"], -700);
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_harvest_still_warns_of_the_companys_negative_and_not_of_a_partners(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, -300, 700).await;
        let api = api.closing(&pool, harvest_id);
        let counted =
            "/stock-balances?negative=true&exclude_closed_harvests=true&exclude_dismissed=true";
        let seen = |owner_id: Option<Uuid>, quantity: i64| {
            json!({
                "product_id": product_id,
                "owner_id": owner_id,
                "harvest_id": harvest_id,
                "quantity": quantity,
            })
        };

        let (_, before) = api.owner(Method::GET, counted, None).await;
        let (_, dismissed) = api
            .owner(
                Method::POST,
                "/stock-balances/dismiss-negative",
                Some(json!({ "balances": [seen(None, -300), seen(Some(api.joao), -700)] })),
            )
            .await;
        let (_, after) = api.owner(Method::GET, counted, None).await;

        assert_eq!(before["meta"]["total"], 1);
        assert_eq!(before["data"][0]["owner_id"], json!(null));
        assert_eq!(before["data"][0]["quantity"], -300);
        assert_eq!(dismissed, json!({ "data": { "dismissed": 1 } }));
        assert_eq!(after["meta"]["total"], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_answers_an_empty_list_of_negative_balances(pool: PgPool) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": 1_000 }] }),
        )
        .await;
        let sale = api
            .created(
                "/movements",
                json!({
                    "kind": "transfer",
                    "transfer_purpose": "sale",
                    "lines": [
                        { "product_id": soybean["id"], "quantity": 600 },
                        { "product_id": soybean["id"], "owner_id": api.joao, "quantity": 600 }
                    ]
                }),
            )
            .await;

        let (status, reversed) = api
            .owner(
                Method::POST,
                &format!("/movements/{}/reverse", sale["id"].as_str().unwrap()),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(reversed["negative_balances"], json!([]));
    }

    #[sqlx::test(migrations = false)]
    async fn the_patch_bodies_refuse_unknown_fields(pool: PgPool) {
        let api = api(&pool).await;
        let product = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;

        let (status, body) = api
            .owner(
                Method::PATCH,
                &format!("/products/{}", product["id"].as_str().unwrap()),
                Some(json!({ "unit": "unit" })),
            )
            .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "bad_request");
    }

    #[sqlx::test(migrations = false)]
    async fn a_seed_answers_the_weight_of_its_package_and_only_null_clears_it(pool: PgPool) {
        let api = api(&pool).await;
        let seed = api
            .created("/products", json!({ "name": "Semente Exemplo", "category": "seed", "subcategory": "soybean", "unit": "kilogram", "package_grams": 20_000 }))
            .await;
        let grain = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let path = |product: &Value| format!("/products/{}", product["id"].as_str().unwrap());
        let change = async |product: &Value, body: Value| {
            api.owner(Method::PATCH, &path(product), Some(body)).await
        };

        assert_eq!(seed["package_grams"], 20_000);
        assert_eq!(grain.get("package_grams"), Some(&Value::Null));
        let (status, renamed) = change(&seed, json!({ "name": "Semente Nova" })).await;
        assert_eq!(status, StatusCode::OK, "{renamed}");
        assert_eq!(renamed["data"]["package_grams"], 20_000);
        for (product, grams) in [(&seed, 0), (&seed, -1), (&grain, 20_000)] {
            let (status, refused) = change(product, json!({ "package_grams": grams })).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
            assert_eq!(refused["error"]["code"], "invalid");
            assert_eq!(refused["error"]["field"], "package_grams");
        }
        let (_, read) = api.owner(Method::GET, &path(&seed), None).await;
        assert_eq!(read["data"]["package_grams"], 20_000);
        let (status, cleared) = change(&seed, json!({ "package_grams": null })).await;
        assert_eq!(status, StatusCode::OK, "{cleared}");
        assert_eq!(cleared["data"]["package_grams"], Value::Null);
        assert_eq!(cleared["data"]["name"], "Semente Nova");
    }

    #[sqlx::test(migrations = false)]
    async fn a_member_without_the_permission_is_forbidden(pool: PgPool) {
        let api = api(&pool).await;

        let (status, body) = api
            .call(
                Some(&["product:read"]),
                Method::GET,
                "/stock-balances",
                None,
            )
            .await;

        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "forbidden");
    }

    #[sqlx::test(migrations = false)]
    async fn filters_that_exclude_each_other_answer_422_with_the_field(pool: PgPool) {
        let api = api(&pool).await;

        let (status, body) = api
            .owner(
                Method::GET,
                &format!("/movements?company_stock=true&owner_id={}", api.joao),
                None,
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["field"], "company_stock");
    }

    #[test]
    fn every_operation_needs_the_active_company_and_has_an_inventory_id() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                assert_eq!(
                    operation["parameters"][0]["$ref"], COMPANY_HEADER,
                    "{method} {path}"
                );
                assert!(
                    operation["operationId"]
                        .as_str()
                        .unwrap()
                        .starts_with("inventory_"),
                    "{method} {path}"
                );
            }
        }
    }

    impl Api {
        fn company(&self, company_id: Uuid) -> Api {
            Api {
                router: self.router.clone(),
                company_id,
                user_id: self.user_id,
                joao: self.joao,
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn every_list_refuses_a_page_or_a_page_size_out_of_bounds(pool: PgPool) {
        let api = api(&pool).await;

        for path in ["/products", "/harvests", "/movements", "/stock-balances"] {
            for query in ["page=0", "per_page=0", "per_page=101"] {
                let (status, body) = api
                    .owner(Method::GET, &format!("{path}?{query}"), None)
                    .await;
                assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}?{query}");
                assert_eq!(body["error"]["code"], "invalid", "{path}?{query}");
            }
            let (status, body) = api
                .owner(Method::GET, &format!("{path}?page=1&per_page=100"), None)
                .await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(body["meta"]["per_page"], 100, "{path}");
            assert_eq!(body["meta"]["total"], 0, "{path}");
            let (status, body) = api
                .owner(Method::GET, &format!("{path}?per_page=many"), None)
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(body["error"]["code"], "bad_request", "{path}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_record_of_another_company_is_not_found_on_every_route(pool: PgPool) {
        let api = api(&pool).await;
        let other = api.company(Uuid::now_v7());
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let harvest = api
            .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": 1_000 }] }),
        )
        .await;
        let sale = api
            .created(
                "/movements",
                json!({
                    "kind": "transfer",
                    "transfer_purpose": "sale",
                    "lines": [
                        { "product_id": soybean["id"], "quantity": 600 },
                        { "product_id": soybean["id"], "owner_id": api.joao, "quantity": 600 }
                    ]
                }),
            )
            .await;
        let (product, harvest, movement) = (
            soybean["id"].as_str().unwrap(),
            harvest["id"].as_str().unwrap(),
            sale["id"].as_str().unwrap(),
        );

        let routes = [
            (Method::GET, format!("/products/{product}"), None),
            (
                Method::PATCH,
                format!("/products/{product}"),
                Some(json!({ "name": "Outro" })),
            ),
            (Method::DELETE, format!("/products/{product}"), None),
            (Method::POST, format!("/products/{product}/purge"), None),
            (Method::GET, format!("/harvests/{harvest}"), None),
            (
                Method::PATCH,
                format!("/harvests/{harvest}"),
                Some(json!({ "name": "Outra" })),
            ),
            (Method::DELETE, format!("/harvests/{harvest}"), None),
            (Method::POST, format!("/harvests/{harvest}/purge"), None),
            (Method::GET, format!("/harvests/{harvest}/costs"), None),
            (Method::GET, format!("/movements/{movement}"), None),
            (Method::POST, format!("/movements/{movement}/reverse"), None),
        ];
        for (method, uri, body) in routes {
            let (status, answer) = other.owner(method.clone(), &uri, body).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
            assert_eq!(answer["error"]["code"], "not_found", "{method} {uri}");
        }
        for path in ["/products", "/harvests", "/movements", "/stock-balances"] {
            let (_, answer) = other.owner(Method::GET, path, None).await;
            assert_eq!(answer["meta"]["total"], 0, "{path}");
        }
        let (status, _) = other
            .owner(
                Method::POST,
                "/movements",
                Some(json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": 1 }] })),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (_, mine) = api
            .owner(Method::GET, &format!("/movements/{movement}"), None)
            .await;
        assert!(mine["data"]["reversed_by_id"].is_null());
    }

    #[sqlx::test(migrations = false)]
    async fn each_route_asks_for_its_own_permission_and_a_purge_only_for_the_owner(pool: PgPool) {
        let api = api(&pool).await;
        let id = Uuid::now_v7();
        let product = json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" });
        let harvest = json!({ "name": "Soja", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" });
        let movement = json!({ "kind": "entry", "lines": [{ "product_id": id, "quantity": 1 }] });
        let routes = [
            (
                Method::POST,
                "/products".to_string(),
                Some(product),
                "product:create",
            ),
            (Method::GET, "/products".to_string(), None, "product:read"),
            (Method::GET, format!("/products/{id}"), None, "product:read"),
            (
                Method::PATCH,
                format!("/products/{id}"),
                Some(json!({ "name": "Outro" })),
                "product:update",
            ),
            (
                Method::DELETE,
                format!("/products/{id}"),
                None,
                "product:delete",
            ),
            (
                Method::POST,
                "/harvests".to_string(),
                Some(harvest),
                "harvest:create",
            ),
            (Method::GET, "/harvests".to_string(), None, "harvest:read"),
            (Method::GET, format!("/harvests/{id}"), None, "harvest:read"),
            (
                Method::PATCH,
                format!("/harvests/{id}"),
                Some(json!({ "name": "Outra" })),
                "harvest:update",
            ),
            (
                Method::DELETE,
                format!("/harvests/{id}"),
                None,
                "harvest:delete",
            ),
            (
                Method::GET,
                format!("/harvests/{id}/costs"),
                None,
                "harvest:read",
            ),
            (
                Method::POST,
                "/movements".to_string(),
                Some(movement),
                "stock_entry_exit:create",
            ),
            (Method::GET, "/movements".to_string(), None, "movement:read"),
            (
                Method::GET,
                format!("/movements/{id}"),
                None,
                "movement:read",
            ),
            (
                Method::POST,
                format!("/movements/{id}/reverse"),
                None,
                "movement:create",
            ),
            (
                Method::GET,
                "/stock-balances".to_string(),
                None,
                "stock_balance:read",
            ),
        ];
        for (method, uri, body, permission) in routes {
            let (without, _) = api
                .call(Some(&[]), method.clone(), &uri, body.clone())
                .await;
            let others: Vec<&str> = crate::PERMISSIONS
                .iter()
                .copied()
                .filter(|other| {
                    !effective_codes(&[*other], IMPLIED_PERMISSIONS).contains(permission)
                })
                .collect();
            let (wrong, _) = api
                .call(Some(&others), method.clone(), &uri, body.clone())
                .await;
            let (exact, _) = api
                .call(Some(&[permission]), method.clone(), &uri, body.clone())
                .await;
            assert_eq!(without, StatusCode::FORBIDDEN, "{method} {uri} without");
            assert_eq!(
                wrong,
                StatusCode::FORBIDDEN,
                "{method} {uri} with the others"
            );
            assert_ne!(
                exact,
                StatusCode::FORBIDDEN,
                "{method} {uri} with {permission}"
            );
        }

        for uri in [
            format!("/products/{id}/purge"),
            format!("/harvests/{id}/purge"),
        ] {
            let (member, _) = api
                .call(Some(crate::PERMISSIONS), Method::POST, &uri, None)
                .await;
            let (owner, _) = api.owner(Method::POST, &uri, None).await;
            assert_eq!(member, StatusCode::FORBIDDEN, "{uri}");
            assert_eq!(owner, StatusCode::NOT_FOUND, "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_changes_of_others_are_only_for_an_owner(pool: PgPool) {
        let api = api(&pool).await;
        let uri = "/movements/changes";

        let (owner, shown) = api.owner(Method::GET, uri, None).await;
        let (member, _) = api
            .call(Some(crate::PERMISSIONS), Method::GET, uri, None)
            .await;

        assert_eq!(owner, StatusCode::OK, "{shown}");
        assert_eq!(shown, json!({ "data": [], "total": 0 }));
        assert_eq!(member, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_between_companies_of_one_owner_moves_the_stock_and_shows_in_both(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (matriz, filial, stranger) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let user_id = Uuid::now_v7();
        let router = router(
            pool.clone(),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(
                FakeMembershipDirectory::default()
                    .allowing(filial, user_id, "stock_entry_exit:create")
                    .allowing(stranger, user_id, "stock_entry_exit:create"),
            ),
            Arc::new(
                FakeCompanyDirectory::default()
                    .with(matriz, "11222333000181")
                    .with(filial, "11222333000262")
                    .with(stranger, "52998224725"),
            ),
            Arc::new(FakeHarvestClosingDirectory::default()),
            Arc::new(FakeCoveredTickets::default()),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeClosedMonths::default()),
            BatchLimits::default(),
            grain_debt_directories(),
            Arc::new(FakeStockChangeDirectory::default()),
            Arc::new(FakeTicketUndoCheck::default()),
        );
        let api = |company_id| Api {
            router: router.clone(),
            company_id,
            user_id,
            joao: Uuid::now_v7(),
        };
        let diesel = json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" });
        let here = api(matriz).created("/products", diesel.clone()).await;
        let there = api(filial).created("/products", diesel.clone()).await;
        let far = api(stranger).created("/products", diesel).await;
        api(matriz)
            .created(
                "/movements",
                json!({ "kind": "entry", "lines": [{ "product_id": here["id"], "quantity": 1_000, "cost": 600 }] }),
            )
            .await;

        let moved = api(matriz)
            .created(
                "/movements",
                json!({
                    "kind": "transfer",
                    "lines": [
                        { "product_id": here["id"], "quantity": 400 },
                        { "company_id": filial, "product_id": there["id"], "quantity": 400 }
                    ]
                }),
            )
            .await;
        let (refused, refusal) = api(matriz)
            .owner(
                Method::POST,
                "/movements",
                Some(json!({
                    "kind": "transfer",
                    "lines": [
                        { "product_id": here["id"], "quantity": 100 },
                        { "company_id": stranger, "product_id": far["id"], "quantity": 100 }
                    ]
                })),
            )
            .await;
        let (_, from_filial) = api(filial)
            .owner(
                Method::GET,
                &format!("/movements/{}", moved["id"].as_str().unwrap()),
                None,
            )
            .await;
        let (_, balances_here) = api(matriz)
            .owner(Method::GET, "/stock-balances", None)
            .await;
        let (_, balances_there) = api(filial)
            .owner(Method::GET, "/stock-balances", None)
            .await;

        assert_eq!(moved["lines"][0]["cost"], -240);
        assert_eq!(moved["lines"][1]["cost"], 240);
        assert_eq!(moved["lines"][1]["company_id"], filial.to_string());
        assert_eq!(balances_here["data"][0]["quantity"], 600);
        assert_eq!(balances_here["data"][0]["value"], 360);
        assert_eq!(balances_there["data"][0]["quantity"], 400);
        assert_eq!(balances_there["data"][0]["value"], 240);
        assert!(from_filial["data"]["lines"][0]["product_name"].is_null());
        assert_eq!(
            from_filial["data"]["lines"][1]["product_name"],
            "Diesel S10"
        );
        assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refusal["error"]["code"], "companies_not_same_owner");
        let (forbidden, _) = api(filial)
            .owner(
                Method::POST,
                "/movements",
                Some(json!({
                    "kind": "transfer",
                    "lines": [
                        { "product_id": there["id"], "quantity": 100 },
                        { "company_id": matriz, "product_id": here["id"], "quantity": 100 }
                    ]
                })),
            )
            .await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN);
    }

    #[sqlx::test(migrations = false)]
    async fn the_line_of_the_other_company_hides_its_ids_and_shows_its_name(pool: PgPool) {
        migrate(&pool).await;
        let (matriz, filial) = (Uuid::now_v7(), Uuid::now_v7());
        let (of_matriz, of_filial) = (Uuid::now_v7(), Uuid::now_v7());
        let member_of_both = Uuid::now_v7();
        let router = router(
            pool.clone(),
            Arc::new(
                FakePartnerDirectory::default()
                    .with(matriz, of_matriz, "João da Silva")
                    .with(filial, of_filial, "Maria Souza"),
            ),
            Arc::new(
                FakeMembershipDirectory::default()
                    .allowing(matriz, member_of_both, "stock_entry_exit:create")
                    .allowing(filial, member_of_both, "stock_entry_exit:create"),
            ),
            Arc::new(
                FakeCompanyDirectory::default()
                    .with(matriz, "11222333000181")
                    .with(filial, "11222333000262")
                    .named(matriz, "Cerealista Matriz")
                    .named(filial, "Cerealista Filial"),
            ),
            Arc::new(FakeHarvestClosingDirectory::default()),
            Arc::new(FakeCoveredTickets::default()),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeClosedMonths::default()),
            BatchLimits::default(),
            grain_debt_directories(),
            Arc::new(FakeStockChangeDirectory::default()),
            Arc::new(FakeTicketUndoCheck::default()),
        );
        let api = |company_id, user_id| Api {
            router: router.clone(),
            company_id,
            user_id,
            joao: of_matriz,
        };
        let mut ids = Vec::new();
        for (company_id, owner_id) in [(matriz, of_matriz), (filial, of_filial)] {
            let api = api(company_id, member_of_both);
            let product = api
                .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
                .await;
            let harvest = api
                .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
                .await;
            let line = json!({ "product_id": product["id"], "owner_id": owner_id, "harvest_id": harvest["id"], "quantity": 1_000 });
            api.created("/movements", json!({ "kind": "entry", "lines": [line] }))
                .await;
            ids.push([
                product["id"].as_str().unwrap().to_string(),
                owner_id.to_string(),
                harvest["id"].as_str().unwrap().to_string(),
            ]);
        }
        let line = |company_id: Uuid, ids: &[String; 3]| json!({ "company_id": company_id, "product_id": ids[0], "owner_id": ids[1], "harvest_id": ids[2], "quantity": 400 });
        let names = ["Cerealista Matriz", "Cerealista Filial"];
        let companies = [matriz, filial];

        for (origin, destination) in [(0, 1), (1, 0)] {
            let sender = api(companies[origin], member_of_both);
            let transfer = json!({
                "kind": "transfer",
                "lines": [
                    line(companies[origin], &ids[origin]),
                    line(companies[destination], &ids[destination])
                ]
            });
            let single = sender.created("/movements", transfer.clone()).await;
            let (status, batch) = sender
                .owner(
                    Method::POST,
                    "/movements/batch",
                    Some(json!({ "movements": [transfer] })),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{batch}");
            let uri = format!("/movements/{}", single["id"].as_str().unwrap());
            let mut answers = vec![(origin, single), (origin, batch["data"][0].clone())];
            for viewer in [origin, destination] {
                for user_id in [member_of_both, Uuid::now_v7()] {
                    let reader = api(companies[viewer], user_id);
                    let read: Option<&[&str]> = Some(&["movement:read"]);
                    let (_, found) = reader.call(read, Method::GET, &uri, None).await;
                    let (_, listed) = reader
                        .call(read, Method::GET, "/movements?kind=transfer", None)
                        .await;
                    answers.push((viewer, found["data"].clone()));
                    let listed = listed["data"].as_array().unwrap().clone();
                    assert!(!listed.is_empty());
                    answers.extend(listed.into_iter().map(|movement| (viewer, movement)));
                }
            }

            for (viewer, movement) in answers {
                let other = 1 - viewer;
                let text = movement.to_string();
                for id in &ids[other] {
                    assert!(!text.contains(id.as_str()), "{movement}");
                }
                let lines = movement["lines"].as_array().unwrap();
                let of = |index: usize| {
                    lines
                        .iter()
                        .find(|line| line["company_id"] == companies[index].to_string())
                        .unwrap()
                };
                let (own, foreign) = (of(viewer), of(other));
                for (field, id) in ["product_id", "owner_id", "harvest_id"]
                    .into_iter()
                    .zip(&ids[viewer])
                {
                    assert_eq!(own[field], id.as_str(), "{movement}");
                    assert_eq!(foreign[field], Value::Null, "{movement}");
                }
                assert_eq!(own["company_name"], Value::Null);
                assert_eq!(foreign["company_name"], names[other]);
                assert_eq!(foreign["product_name"], Value::Null);
                assert_eq!(foreign["owner_name"], Value::Null);
                assert_eq!(foreign["harvest_name"], Value::Null);
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn missing_references_and_invalid_lines_answer_with_their_status_and_field(pool: PgPool) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let stranger = Uuid::now_v7();
        let post = |body: Value| api.owner(Method::POST, "/movements", Some(body));

        let (unknown_product, _) =
            post(json!({ "kind": "entry", "lines": [{ "product_id": stranger, "quantity": 1 }] }))
                .await;
        let (unknown_partner, _) = post(json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "owner_id": stranger, "quantity": 1 }] })).await;
        let (unknown_harvest, _) = post(json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "harvest_id": stranger, "quantity": 1 }] })).await;
        let (zero, zero_body) = post(
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": 0 }] }),
        )
        .await;
        let (second, second_body) = post(json!({
            "kind": "transfer",
            "transfer_purpose": "correction",
            "lines": [
                { "product_id": soybean["id"], "quantity": 10 },
                { "product_id": soybean["id"], "owner_id": api.joao, "quantity": 9 }
            ]
        }))
        .await;
        let (loss, loss_body) = post(
            json!({ "kind": "loss", "lines": [{ "product_id": soybean["id"], "quantity": 1 }] }),
        )
        .await;
        let (reversal, reversal_body) = post(json!({ "kind": "reversal", "lines": [{ "product_id": soybean["id"], "quantity": 1 }] })).await;

        assert_eq!(unknown_product, StatusCode::NOT_FOUND);
        assert_eq!(unknown_partner, StatusCode::NOT_FOUND);
        assert_eq!(unknown_harvest, StatusCode::NOT_FOUND);
        assert_eq!(zero, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(zero_body["error"]["field"], "lines.0.quantity");
        assert_eq!(second, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(second_body["error"]["field"], "lines.1.quantity");
        assert_eq!(loss, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(loss_body["error"]["field"], "reason");
        assert_eq!(reversal, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reversal_body["error"]["field"], "kind");
        let (_, movements) = api.owner(Method::GET, "/movements", None).await;
        assert_eq!(movements["meta"]["total"], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_destination_company_that_does_not_exist_answers_like_one_the_user_cannot_use(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let (matriz, filial, ghost) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let user_id = Uuid::now_v7();
        let router = router(
            pool.clone(),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeMembershipDirectory::default()),
            Arc::new(
                FakeCompanyDirectory::default()
                    .with(matriz, "11222333000181")
                    .with(filial, "11222333000262"),
            ),
            Arc::new(FakeHarvestClosingDirectory::default()),
            Arc::new(FakeCoveredTickets::default()),
            Arc::new(FakeUndoCheck::default()),
            Arc::new(FakeClosedMonths::default()),
            BatchLimits::default(),
            grain_debt_directories(),
            Arc::new(FakeStockChangeDirectory::default()),
            Arc::new(FakeTicketUndoCheck::default()),
        );
        let api = Api {
            router,
            company_id: matriz,
            user_id,
            joao: Uuid::now_v7(),
        };
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": diesel["id"], "quantity": 1_000, "cost": 600 }] }),
        )
        .await;
        let transfer_to = |company: Uuid| {
            api.owner(
                Method::POST,
                "/movements",
                Some(json!({
                    "kind": "transfer",
                    "lines": [
                        { "product_id": diesel["id"], "quantity": 100 },
                        { "company_id": company, "product_id": Uuid::now_v7(), "quantity": 100 }
                    ]
                })),
            )
        };

        let (existing_status, existing_body) = transfer_to(filial).await;
        let (ghost_status, ghost_body) = transfer_to(ghost).await;

        assert_eq!(existing_status, StatusCode::FORBIDDEN);
        assert_eq!(ghost_status, StatusCode::FORBIDDEN);
        assert_eq!(ghost_body["error"]["code"], "forbidden");
        assert_eq!(ghost_body, existing_body);
        let (_, movements) = api.owner(Method::GET, "/movements", None).await;
        assert_eq!(movements["meta"]["total"], 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_entry_that_would_overflow_the_balance_is_refused_as_invalid(pool: PgPool) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let entry = json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": i64::MAX }] });
        api.created("/movements", entry.clone()).await;

        let (status, body) = api.owner(Method::POST, "/movements", Some(entry)).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "lines.0.quantity");
        let (_, movements) = api.owner(Method::GET, "/movements", None).await;
        assert_eq!(movements["meta"]["total"], 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_that_would_overflow_its_destination_is_refused_on_the_destination_quantity(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": i64::MAX }] }),
        )
        .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "owner_id": api.joao, "quantity": 10 }] }),
        )
        .await;

        let (status, body) = api
            .owner(
                Method::POST,
                "/movements",
                Some(json!({
                    "kind": "transfer",
                    "transfer_purpose": "correction",
                    "reason": "Acerto",
                    "lines": [
                        { "product_id": soybean["id"], "owner_id": api.joao, "quantity": 10 },
                        { "product_id": soybean["id"], "quantity": 10 }
                    ]
                })),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "lines.1.quantity");
        let (_, movements) = api.owner(Method::GET, "/movements", None).await;
        assert_eq!(movements["meta"]["total"], 2);
        let (_, balances) = api
            .owner(
                Method::GET,
                &format!("/stock-balances?owner_id={}", api.joao),
                None,
            )
            .await;
        assert_eq!(balances["data"][0]["quantity"], 10);
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_that_would_overflow_a_balance_is_refused_as_invalid_and_can_be_retried(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": 1_000 }] }),
        )
        .await;
        let sale = api
            .created(
                "/movements",
                json!({
                    "kind": "transfer",
                    "transfer_purpose": "sale",
                    "lines": [
                        { "product_id": soybean["id"], "quantity": 600 },
                        { "product_id": soybean["id"], "owner_id": api.joao, "quantity": 600 }
                    ]
                }),
            )
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": soybean["id"], "quantity": i64::MAX - 400 }] }),
        )
        .await;
        let reverse = format!("/movements/{}/reverse", sale["id"].as_str().unwrap());

        let (status, body) = api.owner(Method::POST, &reverse, None).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "lines.0.quantity");
        let (_, unchanged) = api
            .owner(
                Method::GET,
                &format!("/movements/{}", sale["id"].as_str().unwrap()),
                None,
            )
            .await;
        assert!(unchanged["data"]["reversed_by_id"].is_null());
        let (_, movements) = api.owner(Method::GET, "/movements", None).await;
        assert_eq!(movements["meta"]["total"], 3);
        api.created(
            "/movements",
            json!({ "kind": "exit", "lines": [{ "product_id": soybean["id"], "quantity": 600 }] }),
        )
        .await;
        let (retried, reversed) = api.owner(Method::POST, &reverse, None).await;
        assert_eq!(retried, StatusCode::OK, "{reversed}");
        assert!(reversed["data"]["reversed_by_id"].is_string());
    }

    #[sqlx::test(migrations = false)]
    async fn an_exit_used_in_a_removed_harvest_is_not_found_and_writes_nothing(pool: PgPool) {
        let api = api(&pool).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let harvest = api
            .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
            .await;
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [{ "product_id": diesel["id"], "quantity": 100, "cost": 60 }] }),
        )
        .await;
        let (removed, _) = api
            .owner(
                Method::DELETE,
                &format!("/harvests/{}", harvest["id"].as_str().unwrap()),
                None,
            )
            .await;

        let (status, body) = api
            .owner(
                Method::POST,
                "/movements",
                Some(json!({
                    "kind": "exit",
                    "used_in_harvest_id": harvest["id"],
                    "lines": [{ "product_id": diesel["id"], "quantity": 10 }]
                })),
            )
            .await;

        assert_eq!(removed, StatusCode::OK);
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(body["error"]["code"], "not_found");
        let (_, movements) = api.owner(Method::GET, "/movements", None).await;
        assert_eq!(movements["meta"]["total"], 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_stock_an_input_purchase_put_into_a_removed_product_still_shows_with_its_names(
        pool: PgPool,
    ) {
        use crate::application::repositories::traits::movement_repository::{
            MovementRecords, MovementRepository,
        };
        use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
        use crate::enterprise::value_objects::movement::line_cost::LineCost;
        use crate::enterprise::value_objects::movement::origin::MovementOrigin;
        use crate::infra::database::movement_repository::PgMovementRepository;
        use shared_kernel::value_objects::MovementKind;

        let api = api(&pool).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let product_id: Uuid = diesel["id"].as_str().unwrap().parse().unwrap();
        let (status, _) = api
            .owner(Method::DELETE, &format!("/products/{product_id}"), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let entry = Movement::new(MovementDraft {
            company_id: api.company_id,
            kind: MovementKind::Entry,
            origin: MovementOrigin::InputPurchase(Uuid::now_v7()),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: chrono::Utc::now(),
            lines: vec![MovementLine::new(
                api.company_id,
                product_id,
                None,
                None,
                2_000,
                LineCost::Known(1_200),
            )],
        })
        .unwrap();
        let records = |_: &[Movement], _: &[_]| MovementRecords {
            actions: Vec::new(),
            events: Vec::new(),
        };
        PgMovementRepository::with_open_months(pool.clone())
            .register(&[entry], None, &records)
            .await
            .unwrap();

        let (status, listed) = api.owner(Method::GET, "/stock-balances", None).await;
        let (_, with_filter) = api
            .owner(
                Method::GET,
                &format!("/stock-balances?product_id={product_id}&category=fuel"),
                None,
            )
            .await;
        let (_, products) = api.owner(Method::GET, "/products", None).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed["meta"]["total"], 1);
        assert_eq!(listed["data"][0]["product_name"], "Diesel S10");
        assert_eq!(listed["data"][0]["category"], "fuel");
        assert_eq!(listed["data"][0]["subcategory"], "diesel_s10");
        assert_eq!(listed["data"][0]["unit"], "liter");
        assert_eq!(listed["data"][0]["quantity"], 2_000);
        assert_eq!(listed["data"][0]["average_cost"], 600);
        assert_eq!(with_filter["meta"]["total"], 1);
        assert_eq!(products["meta"]["total"], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn one_receipt_of_an_input_purchase_is_undone_by_its_entry_and_the_answers_show_it(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let purchase = Uuid::now_v7();
        let receipts = [Uuid::now_v7(), Uuid::now_v7()];
        let mut entries = Vec::new();
        for receipt in receipts {
            let entry = api
                .created("/movements", json!({ "kind": "entry", "lines": [{ "product_id": diesel["id"], "quantity": 1_000, "cost": 600 }] }))
                .await;
            assert_eq!(entry["input_receipt_id"], Value::Null);
            let id = entry["id"].as_str().unwrap().to_string();
            sqlx::query(
                "UPDATE inventory.movements
                 SET origin = 'input_purchase', origin_id = $1, input_receipt_id = $2
                 WHERE id = $3::uuid",
            )
            .bind(purchase)
            .bind(receipt)
            .bind(&id)
            .execute(&pool)
            .await
            .unwrap();
            entries.push(id);
        }
        let reverse = format!("/movements/{}/reverse", entries[1]);
        let one = json!({ "scope": "receipt", "reason": "Nota trocada" });
        let undo = |body: Value| api.owner(Method::POST, &reverse, Some(body));

        let (unknown, _) = undo(json!({ "scope": "item", "reason": "Nota trocada" })).await;
        let (without_reason, refused) = undo(json!({ "scope": "receipt" })).await;
        let (not_kept, unavailable) = undo(one.clone()).await;
        let api = api.keeping(
            &pool,
            UndoneInputPurchase {
                id: purchase,
                receipt_ids: vec![receipts[1]],
                whole: false,
                reason: Some("Nota trocada".to_string()),
            },
        );
        let (status, undone) = api.owner(Method::POST, &reverse, Some(one)).await;

        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(without_reason, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["error"]["field"], "reason");
        assert_eq!(refused["error"]["message"], "Informe o motivo do estorno.");
        assert_eq!(not_kept, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            unavailable["error"],
            json!({ "code": "input_receipt_reversal_unavailable",
                "message": "Estornar só um recebimento ainda não está disponível." })
        );
        assert_eq!(status, StatusCode::OK, "{undone}");
        assert_eq!(undone["data"]["input_receipt_id"], json!(receipts[1]));
        let reversal = undone["data"]["reversed_by_id"].as_str().unwrap();
        let (_, reversal) = api
            .owner(Method::GET, &format!("/movements/{reversal}"), None)
            .await;
        assert_eq!(reversal["data"]["input_receipt_id"], json!(receipts[1]));
        assert_eq!(reversal["data"]["reason"], Value::Null);
        let (_, other) = api
            .owner(Method::GET, &format!("/movements/{}", entries[0]), None)
            .await;
        assert_eq!(other["data"]["reversed_by_id"], Value::Null);
        let (_, stock) = api.owner(Method::GET, "/stock-balances", None).await;
        assert_eq!(stock["data"][0]["quantity"], 1_000);
    }

    #[sqlx::test(migrations = false)]
    async fn the_grain_debt_routes_answer_the_open_debts_their_totals_and_the_history(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let harvest = api
            .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
            .await;
        let product_id: Uuid = soybean["id"].as_str().unwrap().parse().unwrap();
        let harvest_id: Uuid = harvest["id"].as_str().unwrap().parse().unwrap();
        for (owner_id, quantity) in [(Some(api.joao), -600_000_i64), (None, 100_000)] {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, $4, $5, 0)",
            )
            .bind(api.company_id)
            .bind(product_id)
            .bind(owner_id)
            .bind(harvest_id)
            .bind(quantity)
            .execute(&pool)
            .await
            .unwrap();
        }

        let (status, debts) = api.owner(Method::GET, "/grain-debts", None).await;
        let (_, summary) = api.owner(Method::GET, "/grain-debts/summary", None).await;
        let (history_status, history) = api
            .owner(Method::GET, "/grain-debts/history?action=covered", None)
            .await;
        let (bad_status, bad) = api
            .owner(
                Method::GET,
                "/grain-debts/history?from=2026-12-02T00:00:00Z&to=2026-12-01T00:00:00Z",
                None,
            )
            .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            debts,
            json!({
                "data": [{
                    "owner_id": api.joao,
                    "owner_name": "João da Silva",
                    "owner_is_shareholder": false,
                    "product_id": product_id,
                    "product_name": "Soja",
                    "category": "grain",
                    "unit": "kilogram",
                    "is_residue": false,
                    "harvest_id": harvest_id,
                    "harvest_name": "Soja 2025/26",
                    "open_quantity": 600_000,
                    "status": "open",
                    "actions": { "charge": true, "offset": true, "waive": true },
                    "offset_sources": []
                }],
                "meta": { "page": 1, "per_page": 20, "total": 1 }
            })
        );
        assert_eq!(
            summary,
            json!({ "data": [{
                "product_id": product_id,
                "product_name": "Soja",
                "category": "grain",
                "unit": "kilogram",
                "open_quantity": 600_000,
                "system_total_quantity": -500_000
            }] })
        );
        assert_eq!(history_status, StatusCode::OK);
        assert_eq!(history["data"], json!([]));
        assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(bad["error"]["field"], "to");
    }

    #[sqlx::test(migrations = false)]
    async fn the_owner_charges_a_grain_debt_once_and_its_reversal_is_unavailable(pool: PgPool) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let harvest = api
            .created("/harvests", json!({ "name": "Soja 2025/26", "crop": "soybean", "starts_on": "2025-09-01", "ends_on": "2026-04-30" }))
            .await;
        let product_id: Uuid = soybean["id"].as_str().unwrap().parse().unwrap();
        let harvest_id: Uuid = harvest["id"].as_str().unwrap().parse().unwrap();
        for (owner_id, quantity) in [(Some(api.joao), -600_000_i64), (None, 6_000_000)] {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, $4, $5, 0)",
            )
            .bind(api.company_id)
            .bind(product_id)
            .bind(owner_id)
            .bind(harvest_id)
            .bind(quantity)
            .execute(&pool)
            .await
            .unwrap();
        }
        let body = |confirmed: bool| {
            json!({
                "owner_id": api.joao, "product_id": product_id, "harvest_id": harvest_id,
                "quantity": 600_000, "price_per_sack": 6_000, "expected_open_quantity": 600_000,
                "confirmed": confirmed
            })
        };

        let (member_status, _) = api
            .call(
                Some(&["movement:create", "stock_balance:read"]),
                Method::POST,
                "/grain-debts/charge",
                Some(body(true)),
            )
            .await;
        let (unconfirmed_status, unconfirmed) = api
            .owner(Method::POST, "/grain-debts/charge", Some(body(false)))
            .await;
        let (status, charged) = api
            .owner(Method::POST, "/grain-debts/charge", Some(body(true)))
            .await;
        let (again_status, again) = api
            .owner(Method::POST, "/grain-debts/charge", Some(body(true)))
            .await;
        let movement_id = charged["data"]["movement_id"].as_str().unwrap().to_string();
        let (reverse_status, reverse) = api
            .owner(
                Method::POST,
                &format!("/movements/{movement_id}/reverse"),
                Some(json!({})),
            )
            .await;

        assert_eq!(member_status, StatusCode::FORBIDDEN);
        assert_eq!(unconfirmed_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            unconfirmed["error"],
            json!({ "code": "grain_debt_charge_unconfirmed", "message": "Por enquanto esta cobrança não pode ser estornada. Confira quantidade e preço.", "field": "confirmed" })
        );
        assert_eq!(status, StatusCode::CREATED, "{charged}");
        assert_eq!(charged["data"]["action"], "charged");
        assert_eq!(charged["data"]["price_per_sack"], 6_000);
        assert_eq!(charged["data"]["value"], 60_000);
        assert_eq!(charged["data"]["owner_name"], "João da Silva");
        assert_eq!(charged["data"]["category"], "grain");
        assert_eq!(charged["data"]["unit"], "kilogram");
        let (_, history) = api.owner(Method::GET, "/grain-debts/history", None).await;
        assert_eq!(history["data"][0]["category"], "grain");
        assert_eq!(history["data"][0]["unit"], "kilogram");
        assert_eq!(again_status, StatusCode::NOT_FOUND);
        assert_eq!(again["error"]["code"], "grain_debt_not_found");
        assert_eq!(reverse_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reverse["error"]["code"],
            "grain_debt_charge_reversal_unavailable"
        );
        assert_eq!(
            reverse["error"]["message"],
            "Estornar a cobrança ainda não está disponível."
        );
        let (_, balances) = api.owner(Method::GET, "/stock-balances", None).await;
        assert_eq!(balances["data"][0]["quantity"], 5_400_000);
        assert_eq!(balances["meta"]["total"], 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_residue_settings_select_an_existing_product_and_guard_its_removal(pool: PgPool) {
        let api = api(&pool).await;
        let settings = Api {
            router: residue_settings_router(pool.clone()),
            company_id: api.company_id,
            user_id: api.user_id,
            joao: api.joao,
        };
        let corn = api
            .created("/products", json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }))
            .await;
        let quirera = api
            .created("/products", json!({ "name": "Resíduo de Milho", "category": "animal_feed", "subcategory": "cracked_corn", "unit": "kilogram" }))
            .await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let row = |residue: &Value, expected: Value| json!([{ "grain_product_id": corn["id"], "residue_product_id": residue, "expected_residue_product_id": expected }]);

        let (diesel_status, diesel_error) = settings
            .owner(
                Method::PUT,
                "/residue-settings",
                Some(row(&diesel["id"], Value::Null)),
            )
            .await;
        let (unknown_status, _) = settings
            .owner(
                Method::PUT,
                "/residue-settings",
                Some(row(&json!(Uuid::now_v7()), Value::Null)),
            )
            .await;
        let (status, saved) = settings
            .owner(
                Method::PUT,
                "/residue-settings",
                Some(row(&quirera["id"], Value::Null)),
            )
            .await;
        let (stale_status, _) = settings
            .owner(
                Method::PUT,
                "/residue-settings",
                Some(row(&Value::Null, Value::Null)),
            )
            .await;
        let (reader_status, read) = settings
            .call(
                Some(&["product:read"]),
                Method::GET,
                "/residue-settings",
                None,
            )
            .await;
        let (remove_status, removed) = api
            .owner(
                Method::DELETE,
                &format!("/products/{}", quirera["id"].as_str().unwrap()),
                None,
            )
            .await;

        assert_eq!(diesel_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(diesel_error["error"]["code"], "product_not_in_kilograms");
        assert_eq!(diesel_error["error"]["index"], 0);
        assert_eq!(unknown_status, StatusCode::NOT_FOUND);
        assert_eq!(status, StatusCode::OK, "{saved}");
        assert_eq!(stale_status, StatusCode::CONFLICT);
        assert_eq!(reader_status, StatusCode::OK);
        assert_eq!(
            read,
            json!({ "data": [{
                "grain_product_id": corn["id"],
                "grain_product_name": "Milho",
                "residue_product_id": quirera["id"],
                "residue_product_name": "Resíduo de Milho"
            }] })
        );
        assert_eq!(remove_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            removed["error"],
            json!({ "code": "product_is_residue_product", "message": "Este produto é o resíduo da limpeza de Milho. Tire-o da página Resíduo da limpeza antes de remover." })
        );
        let products: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.products")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(products, 3);
    }

    #[sqlx::test(migrations = false)]
    async fn the_grain_debt_routes_need_stock_balance_read(pool: PgPool) {
        let api = api(&pool).await;

        for uri in [
            "/grain-debts",
            "/grain-debts/summary",
            "/grain-debts/history",
        ] {
            let (status, body) = api
                .call(Some(&["movement:create"]), Method::GET, uri, None)
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
            assert_eq!(body["error"]["code"], "forbidden");
        }
        let (status, _) = api
            .call(
                Some(&["stock_balance:read"]),
                Method::GET,
                "/grain-debts",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    #[sqlx::test(migrations = false)]
    async fn the_history_hides_the_board_price_from_a_reader_without_board_price_or_title_read(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let product_id: Uuid = soybean["id"].as_str().unwrap().parse().unwrap();
        let movement_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
             VALUES ($1, $2, 'transfer', 'grain_debt', $3, 'debt_waived', now(), now())",
        )
        .bind(movement_id)
        .bind(api.company_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, quantity, reference_board_price_id,
                reference_price_per_sack, reason, movement_id, created_by, created_at)
             VALUES ($1, $2, 'waive', $3, $4, 6000000, $5, 12000, 'Acordo com o produtor', $6,
                     $7, now())",
        )
        .bind(Uuid::now_v7())
        .bind(api.company_id)
        .bind(api.joao)
        .bind(product_id)
        .bind(Uuid::now_v7())
        .bind(movement_id)
        .bind(api.user_id)
        .execute(&pool)
        .await
        .unwrap();

        let mut seen = Vec::new();
        for granted in [
            None,
            Some(&["stock_balance:read", "board_price:read"][..]),
            Some(&["stock_balance:read", "title:read"][..]),
            Some(&["stock_balance:read"][..]),
        ] {
            let (status, body) = api
                .call(granted, Method::GET, "/grain-debts/history", None)
                .await;
            assert_eq!(status, StatusCode::OK);
            let entry = &body["data"][0];
            seen.push((
                entry["reference_price_per_sack"].clone(),
                entry["reference_value"].clone(),
                entry["reason"].clone(),
            ));
        }

        let shown = (
            json!(12_000),
            json!(1_200_000),
            json!("Acordo com o produtor"),
        );
        assert_eq!(
            seen,
            [
                shown.clone(),
                shown.clone(),
                shown,
                (Value::Null, Value::Null, json!("Acordo com o produtor")),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_history_shows_a_charge_money_and_board_price_only_to_who_may_read_them(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let product_id: Uuid = soybean["id"].as_str().unwrap().parse().unwrap();
        let movement_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
             VALUES ($1, $2, 'transfer', 'grain_debt', $3, 'sale', now(), now())",
        )
        .bind(movement_id)
        .bind(api.company_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, quantity, price_per_sack,
                reference_board_price_id, reference_price_per_sack, movement_id, created_by,
                created_at)
             VALUES ($1, $2, 'charge', $3, $4, 6000000, 6000, $5, 6500, $6, $7, now())",
        )
        .bind(Uuid::now_v7())
        .bind(api.company_id)
        .bind(api.joao)
        .bind(product_id)
        .bind(Uuid::now_v7())
        .bind(movement_id)
        .bind(api.user_id)
        .execute(&pool)
        .await
        .unwrap();

        let mut seen = Vec::new();
        for granted in [
            None,
            Some(&["stock_balance:read", "board_price:read"][..]),
            Some(&["stock_balance:read"][..]),
        ] {
            let (status, body) = api
                .call(granted, Method::GET, "/grain-debts/history", None)
                .await;
            assert_eq!(status, StatusCode::OK);
            let entry = &body["data"][0];
            assert_eq!(entry["action"], "charged");
            seen.push(json!([
                entry["price_per_sack"],
                entry["value"],
                entry["title_id"],
                entry["reference_price_per_sack"],
                entry["reference_value"],
            ]));
        }

        assert_eq!(
            seen,
            [
                json!([6_000, 600_000, null, 6_500, null]),
                json!([null, null, null, 6_500, null]),
                json!([null, null, null, null, null]),
            ]
        );
    }

    async fn counts(pool: &PgPool) -> (i64, i64, i64) {
        let actions: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.grain_debt_actions")
            .fetch_one(pool)
            .await
            .unwrap();
        let movements: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(pool)
            .await
            .unwrap();
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'MovementRegistered'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        (actions, movements, events)
    }

    fn waiver(api: &Api, product_id: Uuid, harvest_id: Uuid, quantity: i64, open: i64) -> Value {
        json!({
            "owner_id": api.joao, "product_id": product_id, "harvest_id": harvest_id,
            "quantity": quantity, "reason": "  Sobra pequena, acertada na entrega ",
            "expected_open_quantity": open
        })
    }

    async fn balances(pool: &PgPool, product_id: Uuid) -> Vec<i64> {
        sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances
             WHERE product_id = $1 ORDER BY owner_id NULLS FIRST",
        )
        .bind(product_id)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_debt_is_not_charged_with_a_reason_and_the_owner_undoes_it(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 300_000).await;
        let body = waiver(&api, product_id, harvest_id, 300_000, 300_000);

        let (status, waived) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{waived}");
        assert_eq!(waived["data"]["action"], "waived");
        assert_eq!(
            waived["data"]["reason"],
            "Sobra pequena, acertada na entrega"
        );
        assert_eq!(waived["data"]["value"], Value::Null);
        assert!(waived.get("negative_balances").is_none());
        assert_eq!(balances(&pool, product_id).await, [5_700_000, 0]);
        assert_eq!(counts(&pool).await, (1, 1, 1));
        let (_, open) = api.owner(Method::GET, "/grain-debts", None).await;
        assert_eq!(open["meta"]["total"], 0);
        let (again, answer) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body))
            .await;
        assert_eq!(again, StatusCode::NOT_FOUND);
        assert_eq!(answer["error"]["code"], "grain_debt_not_found");

        let movement_id = waived["data"]["movement_id"].as_str().unwrap();
        let (status, _) = api
            .owner(
                Method::POST,
                &format!("/movements/{movement_id}/reverse"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        let undo = format!(
            "/grain-debts/waivers/{}/reverse",
            waived["data"]["action_id"].as_str().unwrap()
        );
        let (status, answer) = api
            .owner(Method::POST, &undo, Some(json!({ "reason": "engano" })))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["field"], "reason");
        let why = json!({ "reason": "Lançado na dívida errada" });
        let (status, undone) = api.owner(Method::POST, &undo, Some(why.clone())).await;
        assert_eq!(status, StatusCode::OK, "{undone}");
        assert_eq!(
            undone["data"]["reversed"]["reason"],
            "Lançado na dívida errada"
        );
        assert_eq!(balances(&pool, product_id).await, [6_000_000, -300_000]);
        let (status, answer) = api.owner(Method::POST, &undo, Some(why)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["code"], "movement_not_reversible");
        assert_eq!(answer["error"]["reason"], "already_reversed");

        let (_, history) = api.owner(Method::GET, "/grain-debts/history", None).await;
        assert_eq!(history["data"][0], undone["data"]);
        let in_the_movements: i64 =
            sqlx::query_scalar("SELECT count(*) FROM inventory.movements WHERE reason IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(in_the_movements, 0);
    }

    async fn typed_texts(pool: &PgPool, text: &str) -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM inventory.grain_debt_actions
                     WHERE reason LIKE $1 OR reversal_reason LIKE $1),
                    (SELECT count(*) FROM outbox.events WHERE payload::text LIKE $1)",
        )
        .bind(format!("%{text}%"))
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_purged_partner_gets_no_waiver_and_an_undo_keeps_no_typed_reason(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 300_000).await;
        let body = waiver(&api, product_id, harvest_id, 100_000, 300_000);
        let (_, waived) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body.clone()))
            .await;
        let undo = format!(
            "/grain-debts/waivers/{}/reverse",
            waived["data"]["action_id"].as_str().unwrap()
        );
        let api = api.without_joao(&pool);

        let (refused, _) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body))
            .await;
        let (short, _) = api
            .owner(Method::POST, &undo, Some(json!({ "reason": "engano" })))
            .await;
        let why = json!({ "reason": "Combinado com o João" });
        let (status, undone) = api.owner(Method::POST, &undo, Some(why)).await;

        assert_eq!(refused, StatusCode::NOT_FOUND);
        assert_eq!(short, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(status, StatusCode::OK, "{undone}");
        assert_eq!(undone["data"]["reversed"]["reason"], FORGOTTEN_REASON);
        assert_eq!(typed_texts(&pool, "Combinado com").await, (0, 0));
        assert_eq!(balances(&pool, product_id).await, [6_000_000, -300_000]);
    }

    #[sqlx::test(migrations = false)]
    async fn an_undo_at_the_same_time_as_the_purge_keeps_no_typed_reason(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 300_000).await;
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());
        for together in [true, false] {
            let body = waiver(&api, product_id, harvest_id, 300_000, 300_000);
            let (_, waived) = api
                .owner(Method::POST, "/grain-debts/waive", Some(body))
                .await;
            let undo = format!(
                "/grain-debts/waivers/{}/reverse",
                waived["data"]["action_id"].as_str().unwrap()
            );
            let entry = inbox("inventory.PartnerPurged");
            let record = |_: u64| action(api.joao);
            let purge = repository.forget_waiver_reasons(api.company_id, api.joao, &entry, &record);
            let why = json!({ "reason": "Combinado com o João" });
            let undo = api.owner(Method::POST, &undo, Some(why));

            let (forgotten, (status, answer)) = if together {
                tokio::join!(purge, undo)
            } else {
                (purge.await, undo.await)
            };

            assert_eq!(forgotten.unwrap(), Some(1));
            assert_eq!(status, StatusCode::OK, "{answer}");
            assert_eq!(typed_texts(&pool, "Combinado com").await.0, 0);
            assert_eq!(typed_texts(&pool, "Sobra pequena").await.0, 0);
        }
        assert_eq!(balances(&pool, product_id).await, [6_000_000, -300_000]);
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_owner_in_person_of_that_company_waives_or_undoes(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 300_000).await;
        let body = waiver(&api, product_id, harvest_id, 100_000, 300_000);
        let (_, waived) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body.clone()))
            .await;
        let undo = format!(
            "/grain-debts/waivers/{}/reverse",
            waived["data"]["action_id"].as_str().unwrap()
        );
        let why = json!({ "reason": "Lançado na dívida errada" });
        let before = counts(&pool).await;
        let everything = ["movement:create", "stock_balance:read", "title:create"];
        let granted = || -> BTreeSet<String> { everything.map(String::from).into_iter().collect() };

        for (uri, body) in [("/grain-debts/waive", &body), (undo.as_str(), &why)] {
            for barred in [
                Actor::user(None, api.user_id, api.company_id, false, granted()),
                Actor::integration(None, Uuid::now_v7(), api.company_id, granted()),
                Actor::user(None, api.user_id, api.company_id, true, BTreeSet::new())
                    .with_assistant_connection(Uuid::now_v7()),
            ] {
                let (status, _) = api
                    .call_as(barred, Method::POST, uri, Some(body.clone()))
                    .await;
                assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
            }
            let elsewhere = Actor::user(None, api.user_id, Uuid::now_v7(), true, BTreeSet::new());
            let (status, _) = api
                .call_as(elsewhere, Method::POST, uri, Some(body.clone()))
                .await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
        assert_eq!(counts(&pool).await, before);
        assert_eq!(balances(&pool, product_id).await, [5_900_000, -200_000]);
    }

    #[sqlx::test(migrations = false)]
    async fn every_refused_waiver_answers_its_rule_and_writes_nothing(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 60_000, 300_000).await;
        let before = counts(&pool).await;

        for (changes, status, code) in [
            (json!({ "reason": "Acordo" }), 422, "invalid"),
            (json!({ "quantity": 0 }), 422, "invalid"),
            (json!({ "quantity": 300_001 }), 422, "grain_debt_exceeded"),
            (
                json!({ "expected_open_quantity": 299_999 }),
                409,
                "grain_debt_changed",
            ),
            (json!({ "owner_id": Uuid::now_v7() }), 404, "not_found"),
            (json!({ "harvest_id": Uuid::now_v7() }), 404, "not_found"),
        ] {
            let mut body = waiver(&api, product_id, harvest_id, 300_000, 300_000);
            for (key, value) in changes.as_object().unwrap() {
                body[key] = value.clone();
            }
            let (answered, answer) = api
                .owner(Method::POST, "/grain-debts/waive", Some(body))
                .await;
            assert_eq!(
                (answered.as_u16(), answer["error"]["code"].as_str().unwrap()),
                (status, code),
                "{changes}"
            );
        }
        assert_eq!(counts(&pool).await, before);
        assert_eq!(balances(&pool, product_id).await, [60_000, -300_000]);
    }

    #[sqlx::test(migrations = false)]
    async fn grain_is_let_go_without_own_stock_but_residue_is_not(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 60_000, 300_000).await;
        let residue = |is_residue: bool| {
            sqlx::query("UPDATE inventory.products SET is_residue = $2 WHERE id = $1")
                .bind(product_id)
                .bind(is_residue)
                .execute(&pool)
        };
        let body = waiver(&api, product_id, harvest_id, 300_000, 300_000);

        residue(true).await.unwrap();
        let (status, answer) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["code"], "insufficient_stock");
        assert_eq!(
            answer["error"]["message"],
            "A companhia só tem 60 kg de Soja. Registre a entrada que falta ou doe até 60 kg."
        );
        assert_eq!(balances(&pool, product_id).await, [60_000, -300_000]);
        let within = waiver(&api, product_id, harvest_id, 60_000, 300_000);
        let (status, answer) = api
            .owner(Method::POST, "/grain-debts/waive", Some(within))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        let rest = waiver(&api, product_id, harvest_id, 240_000, 240_000);
        let (status, answer) = api
            .owner(Method::POST, "/grain-debts/waive", Some(rest.clone()))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            answer["error"]["message"],
            "O estoque da companhia não tem 240 kg de Soja para esta doação. Registre a entrada que falta ou doe uma quantidade menor."
        );

        residue(false).await.unwrap();
        let (status, answer) = api
            .owner(Method::POST, "/grain-debts/waive", Some(rest))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        assert_eq!(answer["negative_balances"][0]["quantity"], -240_000);
        assert_eq!(balances(&pool, product_id).await, [-240_000, 0]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_loss_of_another_product_is_refused_with_its_own_text(pool: PgPool) {
        let api = api(&pool).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let product_id: Uuid = diesel["id"].as_str().unwrap().parse().unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, NULL, -50000, 0)",
        )
        .bind(api.company_id)
        .bind(product_id)
        .bind(api.joao)
        .execute(&pool)
        .await
        .unwrap();

        let (status, answer) = api
            .owner(
                Method::POST,
                "/grain-debts/waive",
                Some(json!({
                    "owner_id": api.joao, "product_id": product_id, "harvest_id": null,
                    "quantity": 50_000, "reason": "Sobra pequena, acertada na entrega",
                    "expected_open_quantity": 50_000
                })),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["code"], "insufficient_stock");
        assert_eq!(
            answer["error"]["message"],
            "O estoque da companhia não tem Diesel S10 que baste em sem safra para absorver esta perda. Registre as entradas que faltam antes de não cobrar."
        );
        assert_eq!(balances(&pool, product_id).await, [-50_000]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_history_says_which_debts_were_of_the_residue(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 300_000).await;
        let body = waiver(&api, product_id, harvest_id, 300_000, 300_000);
        let (_, waived) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body))
            .await;
        assert_eq!(waived["data"]["is_residue"], false, "{waived}");

        sqlx::query("UPDATE inventory.products SET is_residue = true WHERE id = $1")
            .bind(product_id)
            .execute(&pool)
            .await
            .unwrap();
        let (_, history) = api.owner(Method::GET, "/grain-debts/history", None).await;
        assert_eq!(history["data"][0]["is_residue"], true, "{history}");

        let undo = format!(
            "/grain-debts/waivers/{}/reverse",
            waived["data"]["action_id"].as_str().unwrap()
        );
        let why = json!({ "reason": "Lançado na dívida errada" });
        let (_, undone) = api.owner(Method::POST, &undo, Some(why)).await;
        assert_eq!(undone["data"]["is_residue"], true, "{undone}");
    }

    #[sqlx::test(migrations = false)]
    async fn two_owners_at_once_let_the_same_debt_go_once_and_undo_it_once(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 300_000).await;
        let ask = || {
            let body = waiver(&api, product_id, harvest_id, 300_000, 300_000);
            api.owner(Method::POST, "/grain-debts/waive", Some(body))
        };

        let (first, second) = tokio::join!(ask(), ask());

        let (saved, refused): (Vec<_>, Vec<_>) = [first, second]
            .into_iter()
            .partition(|(status, _)| *status == StatusCode::CREATED);
        assert_eq!((saved.len(), refused.len()), (1, 1));
        assert_eq!(refused[0].0, StatusCode::NOT_FOUND);
        assert_eq!(balances(&pool, product_id).await, [5_700_000, 0]);

        let undo = format!(
            "/grain-debts/waivers/{}/reverse",
            saved[0].1["data"]["action_id"].as_str().unwrap()
        );
        let why = || Some(json!({ "reason": "Lançado na dívida errada" }));
        let (first, second) = tokio::join!(
            api.owner(Method::POST, &undo, why()),
            api.owner(Method::POST, &undo, why())
        );

        let undone = [first.0, second.0]
            .into_iter()
            .filter(|status| *status == StatusCode::OK)
            .count();
        assert_eq!(undone, 1);
        assert_eq!(balances(&pool, product_id).await, [6_000_000, -300_000]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_month_refuses_a_waiver_and_its_undoing(pool: PgPool) {
        use chrono::Datelike;
        let months = Arc::new(FakeClosedMonths::default());
        let api = api_with(&pool, months.clone()).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 300_000).await;
        let month = chrono::Utc::now()
            .with_timezone(&chrono_tz::America::Sao_Paulo)
            .date_naive()
            .with_day(1)
            .unwrap();
        let body = waiver(&api, product_id, harvest_id, 300_000, 300_000);

        months.close(api.company_id, month);
        let (status, answer) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["code"], "period_closed");
        months.reopen(api.company_id, month);
        let (_, waived) = api
            .owner(Method::POST, "/grain-debts/waive", Some(body))
            .await;
        months.close(api.company_id, month);
        let undo = format!(
            "/grain-debts/waivers/{}/reverse",
            waived["data"]["action_id"].as_str().unwrap()
        );
        let why = json!({ "reason": "Lançado na dívida errada" });
        let (status, answer) = api.owner(Method::POST, &undo, Some(why)).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["code"], "period_closed");
        assert_eq!(balances(&pool, product_id).await, [5_700_000, 0]);
    }

    #[sqlx::test(migrations = false)]
    async fn every_refused_charge_answers_its_rule_and_writes_nothing(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 6_000_000).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let before = counts(&pool).await;
        let ask = |changes: Value| {
            let mut body = json!({
                "owner_id": api.joao, "product_id": product_id, "harvest_id": harvest_id,
                "quantity": 600_000, "price_per_sack": 6_000, "expected_open_quantity": 6_000_000,
                "confirmed": true
            });
            for (key, value) in changes.as_object().unwrap() {
                body[key] = value.clone();
            }
            body
        };
        let today = chrono::Utc::now().date_naive();

        let mut answers = Vec::new();
        for changes in [
            json!({ "price_per_sack": 0 }),
            json!({ "quantity": 29_999, "price_per_sack": 1 }),
            json!({ "due_on": today - chrono::Duration::days(2) }),
            json!({ "confirmed": false }),
            json!({ "expected_open_quantity": 5_000_000 }),
            json!({ "quantity": 6_000_001 }),
            json!({ "owner_id": Uuid::now_v7() }),
            json!({ "product_id": Uuid::now_v7() }),
            json!({ "harvest_id": Uuid::now_v7() }),
            json!({ "product_id": diesel["id"], "harvest_id": null }),
        ] {
            let (status, body) = api
                .owner(Method::POST, "/grain-debts/charge", Some(ask(changes)))
                .await;
            answers.push((
                status.as_u16(),
                body["error"]["code"].as_str().unwrap_or("").to_string(),
            ));
        }
        let mut without_confirmed = ask(json!({}));
        without_confirmed
            .as_object_mut()
            .unwrap()
            .remove("confirmed");
        let (missing_status, missing) = api
            .owner(Method::POST, "/grain-debts/charge", Some(without_confirmed))
            .await;
        let (unknown_status, _) = api
            .owner(
                Method::POST,
                "/grain-debts/charge",
                Some(ask(json!({ "board_price_shown": 6_500 }))),
            )
            .await;

        assert_eq!(answers[0].0, 422, "{answers:?}");
        assert_eq!(answers[0].1, "invalid");
        assert_eq!(
            answers[1],
            (422, "grain_debt_charge_value_too_small".into())
        );
        assert_eq!(answers[2], (422, "invalid".into()));
        assert_eq!(answers[3], (422, "grain_debt_charge_unconfirmed".into()));
        assert_eq!(answers[4], (409, "grain_debt_changed".into()));
        assert_eq!(answers[5], (422, "grain_debt_exceeded".into()));
        assert_eq!(answers[6], (404, "not_found".into()));
        assert_eq!(answers[7], (404, "not_found".into()));
        assert_eq!(answers[8], (404, "not_found".into()));
        assert_eq!(answers[9], (422, "grain_debt_charge_not_grain".into()));
        assert_eq!(missing_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(missing["error"]["code"], "grain_debt_charge_unconfirmed");
        assert_eq!(unknown_status, StatusCode::BAD_REQUEST);
        assert_eq!(counts(&pool).await, before);
        let balances: Vec<(Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT owner_id, quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 ORDER BY owner_id NULLS FIRST",
        )
        .bind(api.company_id)
        .bind(product_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(balances, [(None, 6_000_000), (Some(api.joao), -6_000_000)]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_charge_of_a_residue_product_writes_nothing(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 60_000, 6_000_000).await;
        let body = json!({
            "owner_id": api.joao, "product_id": product_id, "harvest_id": harvest_id,
            "quantity": 600_000, "price_per_sack": 6_000, "expected_open_quantity": 6_000_000,
            "confirmed": true
        });
        let before = counts(&pool).await;

        sqlx::query("UPDATE inventory.products SET is_residue = true WHERE id = $1")
            .bind(product_id)
            .execute(&pool)
            .await
            .unwrap();
        let (residue_status, residue) = api
            .owner(Method::POST, "/grain-debts/charge", Some(body))
            .await;

        assert_eq!(residue_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            residue["error"],
            json!({ "code": "residue_debt_grain_only", "message": "A quirera é cobrada em grão, nunca em dinheiro." })
        );
        assert_eq!(counts(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_owner_charges_and_only_the_owner_is_offered_the_charge(pool: PgPool) {
        let api = api(&pool).await;
        let (product_id, harvest_id) = api.seeded_debt(&pool, 6_000_000, 6_000_000).await;
        let body = json!({
            "owner_id": api.joao, "product_id": product_id, "harvest_id": harvest_id,
            "quantity": 600_000, "price_per_sack": 6_000, "expected_open_quantity": 6_000_000,
            "confirmed": true
        });
        let key = || {
            Actor::integration(
                None,
                Uuid::now_v7(),
                api.company_id,
                ["movement:create", "stock_balance:read"]
                    .map(String::from)
                    .into_iter()
                    .collect(),
            )
        };
        let before = counts(&pool).await;

        let (key_status, _) = api
            .call_as(
                key(),
                Method::POST,
                "/grain-debts/charge",
                Some(body.clone()),
            )
            .await;
        let (assistant_status, _) = api
            .call_as(
                Actor::user(None, api.user_id, api.company_id, true, BTreeSet::new())
                    .with_assistant_connection(Uuid::now_v7()),
                Method::POST,
                "/grain-debts/charge",
                Some(body.clone()),
            )
            .await;
        let (member_status, _) = api
            .call(
                Some(&["movement:create", "stock_balance:read", "title:create"]),
                Method::POST,
                "/grain-debts/charge",
                Some(body),
            )
            .await;
        let (_, member_list) = api
            .call(
                Some(&["movement:create", "stock_balance:read"]),
                Method::GET,
                "/grain-debts",
                None,
            )
            .await;
        let (_, key_list) = api.call_as(key(), Method::GET, "/grain-debts", None).await;
        let (_, owner_list) = api.owner(Method::GET, "/grain-debts", None).await;

        assert_eq!(key_status, StatusCode::FORBIDDEN);
        assert_eq!(assistant_status, StatusCode::FORBIDDEN);
        assert_eq!(member_status, StatusCode::FORBIDDEN);
        assert_eq!(counts(&pool).await, before);
        assert_eq!(
            member_list["data"][0]["actions"],
            json!({ "charge": false, "offset": false, "waive": false })
        );
        assert_eq!(
            key_list["data"][0]["actions"],
            json!({ "charge": false, "offset": false, "waive": false })
        );
        assert_eq!(owner_list["data"][0]["actions"]["charge"], true);
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_key_reads_the_history_without_names_or_reasons_but_with_the_partner(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let (product_id, _) = api.seeded_debt(&pool, 6_000_000, 6_000_000).await;
        let original = Uuid::now_v7();
        let reversal = Uuid::now_v7();
        for (id, kind, origin, origin_id, purpose) in [
            (
                original,
                "transfer",
                "grain_debt",
                Uuid::now_v7(),
                Some("debt_waived"),
            ),
            (reversal, "reversal", "reversal", original, None),
        ] {
            sqlx::query(
                "INSERT INTO inventory.movements
                   (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at,
                    created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, now(), now())",
            )
            .bind(id)
            .bind(api.company_id)
            .bind(kind)
            .bind(origin)
            .bind(origin_id)
            .bind(purpose)
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, quantity, reason, movement_id,
                created_by, created_at, reversal_movement_id, reversed_by, reversed_at,
                reversal_reason)
             VALUES ($1, $2, 'waive', $3, $4, 6000000, 'Acordo com o produtor', $5, $6, now(),
                     $7, $6, now(), 'Lançado por engano')",
        )
        .bind(Uuid::now_v7())
        .bind(api.company_id)
        .bind(api.joao)
        .bind(product_id)
        .bind(original)
        .bind(api.user_id)
        .bind(reversal)
        .execute(&pool)
        .await
        .unwrap();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            api.company_id,
            ["stock_balance:read"]
                .map(String::from)
                .into_iter()
                .collect(),
        );

        let (key_status, by_key) = api
            .call_as(key, Method::GET, "/grain-debts/history", None)
            .await;
        let (_, by_member) = api
            .call(
                Some(&["stock_balance:read"]),
                Method::GET,
                "/grain-debts/history",
                None,
            )
            .await;

        assert_eq!(key_status, StatusCode::OK);
        let entry = &by_key["data"][0];
        assert_eq!(entry["owner_name"], "João da Silva");
        assert_eq!(entry["category"], "grain");
        assert_eq!(entry["unit"], "kilogram");
        assert_eq!(entry["user_name"], Value::Null);
        assert_eq!(entry["reason"], Value::Null);
        assert_eq!(entry["reversed"]["by_name"], Value::Null);
        assert_eq!(entry["reversed"]["reason"], Value::Null);
        assert_ne!(entry["reversed"]["at"], Value::Null);
        assert_eq!(by_member["data"][0]["reason"], "Acordo com o produtor");
        assert_eq!(
            by_member["data"][0]["reversed"]["reason"],
            "Lançado por engano"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_residue_settings_need_their_permissions_and_ignore_other_companies(pool: PgPool) {
        let api = api(&pool).await;
        let settings = Api {
            router: residue_settings_router(pool.clone()),
            company_id: api.company_id,
            user_id: api.user_id,
            joao: api.joao,
        };
        let corn = api
            .created("/products", json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }))
            .await;
        let quirera = api
            .created("/products", json!({ "name": "Resíduo de Milho", "category": "animal_feed", "subcategory": "cracked_corn", "unit": "kilogram" }))
            .await;
        let other = Api {
            router: residue_settings_router(pool.clone()),
            company_id: Uuid::now_v7(),
            user_id: api.user_id,
            joao: api.joao,
        };
        let row = json!([{ "grain_product_id": corn["id"], "residue_product_id": quirera["id"], "expected_residue_product_id": null }]);

        let mut denied = Vec::new();
        for granted in [
            &["product:read"][..],
            &["product:create", "product:delete"][..],
            &["product:read", "product:update"][..],
            &[][..],
        ] {
            let (status, _) = settings
                .call(
                    Some(granted),
                    Method::PUT,
                    "/residue-settings",
                    Some(row.clone()),
                )
                .await;
            denied.push(status);
        }
        let (no_read, _) = settings
            .call(
                Some(&["product:update"]),
                Method::GET,
                "/residue-settings",
                None,
            )
            .await;
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            api.company_id,
            ["product:read"].map(String::from).into_iter().collect(),
        );
        let (key_put, _) = settings
            .call_as(key, Method::PUT, "/residue-settings", Some(row.clone()))
            .await;
        let (foreign_status, _) = other
            .owner(Method::PUT, "/residue-settings", Some(row))
            .await;
        let (_, foreign_read) = other.owner(Method::GET, "/residue-settings", None).await;
        let set: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.products
             WHERE residue_product_id IS NOT NULL OR is_residue",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(denied, [StatusCode::FORBIDDEN; 4]);
        assert_eq!(no_read, StatusCode::FORBIDDEN);
        assert_eq!(key_put, StatusCode::FORBIDDEN);
        assert_eq!(foreign_status, StatusCode::NOT_FOUND);
        assert_eq!(foreign_read, json!({ "data": [] }));
        assert_eq!(set, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_residue_report_answers_the_period_to_who_reads_movements_and_balances(
        pool: PgPool,
    ) {
        let api = api(&pool).await;
        let residues = |company_id: Uuid| Api {
            router: residue_settings_router(pool.clone()),
            company_id,
            user_id: api.user_id,
            joao: api.joao,
        };
        let (here, elsewhere) = (residues(api.company_id), residues(Uuid::now_v7()));
        let corn = api
            .created("/products", json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }))
            .await;
        let quirera = api
            .created("/products", json!({ "name": "Resíduo de Milho", "category": "animal_feed", "subcategory": "cracked_corn", "unit": "kilogram" }))
            .await;
        let row = json!([{ "grain_product_id": corn["id"], "residue_product_id": quirera["id"], "expected_residue_product_id": null }]);
        let (status, _) = here
            .owner(Method::PUT, "/residue-settings", Some(row))
            .await;
        assert_eq!(status, StatusCode::OK);
        api.created(
            "/movements",
            json!({ "kind": "entry", "occurred_at": "2025-03-10T12:00:00-03:00", "lines": [{ "product_id": quirera["id"], "quantity": 1_200_000, "cost": 0 }] }),
        )
        .await;
        let march = "/residue-report?from=2025-03-01&to=2025-03-31";
        let reader: &[&str] = &["movement:read", "stock_balance:read"];

        let (status, report) = here.call(Some(reader), Method::GET, march, None).await;
        let (_, foreign) = elsewhere.call(Some(reader), Method::GET, march, None).await;

        assert_eq!(status, StatusCode::OK, "{report}");
        assert_eq!(
            report,
            json!({ "data": {
                "ever_produced": false,
                "products": [{
                    "product_id": quirera["id"],
                    "product_name": "Resíduo de Milho",
                    "removed": false,
                    "opening": 0,
                    "produced": 0,
                    "bought": 1_200_000,
                    "sold": 0,
                    "donated": 0,
                    "without_buyer": 0,
                    "used": 0,
                    "corrections": 0,
                    "other": 0,
                    "closing": 1_200_000
                }]
            } })
        );
        assert_eq!(
            foreign,
            json!({ "data": { "ever_produced": false, "products": [] } })
        );
        for granted in reader {
            let (status, refused) = here.call(Some(&[*granted]), Method::GET, march, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{granted}");
            assert_eq!(refused["error"]["code"], "forbidden");
        }
        for (query, expected) in [
            ("from=2025-03-01", StatusCode::BAD_REQUEST),
            (
                "from=2025-03-31&to=2025-03-01",
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                "from=2025-01-01&to=2026-01-02",
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
        ] {
            let uri = format!("/residue-report?{query}");
            let (status, _) = here.owner(Method::GET, &uri, None).await;
            assert_eq!(status, expected, "{query}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn only_a_transfer_without_charge_is_marked_in_its_row(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, joao, bento) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let api = Api {
            router: router(
                pool.clone(),
                Arc::new(
                    FakePartnerDirectory::default()
                        .with(company_id, joao, "João")
                        .with(company_id, bento, "Bento"),
                ),
                Arc::new(FakeMembershipDirectory::default()),
                Arc::new(FakeCompanyDirectory::default()),
                Arc::new(FakeHarvestClosingDirectory::default()),
                Arc::new(FakeCoveredTickets::default()),
                Arc::new(FakeUndoCheck::default()),
                Arc::new(FakeClosedMonths::default()),
                BatchLimits::default(),
                grain_debt_directories(),
                Arc::new(FakeStockChangeDirectory::default()),
                Arc::new(FakeTicketUndoCheck::default()),
            ),
            company_id,
            user_id: Uuid::now_v7(),
            joao,
        };
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let line = |owner: Uuid, quantity: i64| json!({ "product_id": soybean["id"], "owner_id": owner, "quantity": quantity });
        api.created(
            "/movements",
            json!({ "kind": "entry", "lines": [line(joao, 100)] }),
        )
        .await;
        for without_charge in [false, true] {
            api.created("/movements", json!({ "kind": "transfer", "transfer_purpose": "correction", "without_charge": without_charge, "reason": "Sacas", "lines": [line(joao, 10), line(bento, 10)] })).await;
        }

        let marks: Vec<Option<bool>> = sqlx::query_scalar(
            "SELECT without_charge FROM inventory.movements ORDER BY created_at, id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        assert_eq!(marks, [None, None, Some(true)]);
    }

    fn october() -> chrono::NaiveDate {
        "2026-10-01".parse().unwrap()
    }

    fn assert_closed(answer: &(StatusCode, Value), index: Option<u64>) {
        let (status, body) = answer;
        assert_eq!(*status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "period_closed", "{body}");
        assert_eq!(body["error"]["index"].as_u64(), index, "{body}");
        assert_eq!(
            body["error"]["message"],
            "O mês 10/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês."
        );
    }

    async fn movements(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_manual_movement_of_a_closed_month_is_refused_alone_in_a_batch_and_in_its_preview(
        pool: PgPool,
    ) {
        let months: Arc<FakeClosedMonths> = Arc::default();
        let api = api_with(&pool, months.clone()).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let entry = |occurred_at: &str| {
            json!({
                "kind": "entry",
                "occurred_at": occurred_at,
                "lines": [{ "product_id": diesel["id"], "quantity": 1_000, "cost": 600 }]
            })
        };
        let (inside, outside) = ("2026-10-31T23:59:59-03:00", "2026-11-01T00:00:00-03:00");
        months.close(api.company_id, october());

        let alone = api
            .owner(Method::POST, "/movements", Some(entry(inside)))
            .await;
        assert_closed(&alone, None);
        for items in [[inside, outside], [outside, inside]] {
            let index = items.iter().position(|at| *at == inside).unwrap() as u64;
            let body = json!({ "movements": items.map(entry) });
            for uri in ["/movements/batch/preview", "/movements/batch"] {
                let answer = api.owner(Method::POST, uri, Some(body.clone())).await;
                assert_closed(&answer, Some(index));
            }
        }
        assert_eq!(movements(&pool).await, 0);

        api.created("/movements", entry(outside)).await;
        months.reopen(api.company_id, october());
        api.created("/movements", entry(inside)).await;
        assert_eq!(movements(&pool).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_of_a_movement_in_a_closed_month_is_refused_until_it_is_reopened(
        pool: PgPool,
    ) {
        let months: Arc<FakeClosedMonths> = Arc::default();
        let api = api_with(&pool, months.clone()).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        api.created(
            "/movements",
            json!({
                "kind": "entry",
                "occurred_at": "2026-10-15T12:00:00-03:00",
                "lines": [{ "product_id": diesel["id"], "quantity": 1_000, "cost": 600 }]
            }),
        )
        .await;
        let transfer = api
            .created(
                "/movements",
                json!({
                    "kind": "transfer",
                    "occurred_at": "2026-10-16T12:00:00-03:00",
                    "transfer_purpose": "sale",
                    "lines": [
                        { "product_id": diesel["id"], "quantity": 400 },
                        { "product_id": diesel["id"], "owner_id": api.joao, "quantity": 400 }
                    ]
                }),
            )
            .await;
        months.close(api.company_id, october());

        let undo = async || {
            api.owner(
                Method::POST,
                &format!("/movements/{}/reverse", transfer["id"].as_str().unwrap()),
                Some(json!({ "reason": "Lançado errado" })),
            )
            .await
        };

        assert_closed(&undo().await, None);
        assert_eq!(movements(&pool).await, 2);

        months.reopen(api.company_id, october());
        let (status, body) = undo().await;

        assert!(status.is_success(), "{body}");
        assert_eq!(movements(&pool).await, 3);
        let on_the_original_day: bool = sqlx::query_scalar(
            "SELECT occurred_at = '2026-10-16T12:00:00-03:00' FROM inventory.movements WHERE kind = 'reversal'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(on_the_original_day);
    }

    #[derive(Default)]
    struct UnansweredOnce(std::sync::atomic::AtomicBool);

    #[async_trait::async_trait]
    impl ClosedMonths for UnansweredOnce {
        async fn closed(
            &self,
            _: Uuid,
            _: &[chrono::NaiveDate],
        ) -> Result<std::collections::BTreeSet<chrono::NaiveDate>, shared_kernel::RepositoryError>
        {
            if self.0.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return Ok(Default::default());
            }
            Err(sqlx::Error::PoolTimedOut.into())
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_unanswered_month_check_writes_nothing_and_trying_again_works(pool: PgPool) {
        let api = api_with(&pool, Arc::new(UnansweredOnce::default())).await;
        let diesel = api
            .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
            .await;
        let entry = json!({
            "kind": "entry",
            "occurred_at": "2026-10-15T12:00:00-03:00",
            "lines": [{ "product_id": diesel["id"], "quantity": 1_000, "cost": 600 }]
        });

        let (status, _) = api
            .owner(Method::POST, "/movements", Some(entry.clone()))
            .await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(movements(&pool).await, 0);
        api.created("/movements", entry).await;
        assert_eq!(movements(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_between_companies_needs_the_month_open_in_both(pool: PgPool) {
        migrate(&pool).await;
        let (matriz, filial) = (Uuid::now_v7(), Uuid::now_v7());
        let user_id = Uuid::now_v7();
        let months: Arc<FakeClosedMonths> = Arc::default();
        let router = router(
            pool.clone(),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeMembershipDirectory::default().allowing(
                filial,
                user_id,
                "stock_entry_exit:create",
            )),
            Arc::new(
                FakeCompanyDirectory::default()
                    .with(matriz, "11222333000181")
                    .with(filial, "11222333000262"),
            ),
            Arc::new(FakeHarvestClosingDirectory::default()),
            Arc::new(FakeCoveredTickets::default()),
            Arc::new(FakeUndoCheck::default()),
            months.clone(),
            BatchLimits::default(),
            grain_debt_directories(),
            Arc::new(FakeStockChangeDirectory::default()),
            Arc::new(FakeTicketUndoCheck::default()),
        );
        let api = |company_id| Api {
            router: router.clone(),
            company_id,
            user_id,
            joao: Uuid::now_v7(),
        };
        let diesel = json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" });
        let here = api(matriz).created("/products", diesel.clone()).await;
        let there = api(filial).created("/products", diesel).await;
        api(matriz)
            .created(
                "/movements",
                json!({
                    "kind": "entry",
                    "occurred_at": "2026-10-01T00:00:00-03:00",
                    "lines": [{ "product_id": here["id"], "quantity": 1_000, "cost": 600 }]
                }),
            )
            .await;
        let transfer = json!({
            "kind": "transfer",
            "occurred_at": "2026-10-20T12:00:00-03:00",
            "lines": [
                { "product_id": here["id"], "quantity": 400 },
                { "company_id": filial, "product_id": there["id"], "quantity": 400 }
            ]
        });
        let send = || {
            let api = api(matriz);
            let transfer = transfer.clone();
            async move { api.owner(Method::POST, "/movements", Some(transfer)).await }
        };

        months.close(matriz, october());
        assert_closed(&send().await, None);
        months.reopen(matriz, october());
        months.close(filial, october());
        let (status, body) = send().await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "period_closed");
        assert_eq!(
            body["error"]["message"],
            "O mês 10/2026 está fechado na empresa Empresa 11222333000262. Lançamentos entre empresas precisam do mês aberto nas duas."
        );
        assert_eq!(movements(&pool).await, 1);
        months.reopen(filial, october());
        assert_eq!(send().await.0, StatusCode::CREATED);
    }

    /// João's ticket of 500 sacas in October, in this harvest, and the address of its movement.
    async fn ticket_entry(api: &Api, pool: &PgPool) -> (Value, Value, String) {
        let soybean = api
            .created("/products", json!({ "name": "Soja", "category": "grain", "subcategory": "soybean", "unit": "kilogram" }))
            .await;
        let harvest = api
            .created("/harvests", json!({ "name": "Soja 2026/27", "crop": "soybean", "starts_on": "2026-09-01", "ends_on": "2027-04-30" }))
            .await;
        let entry = api
            .created(
                "/movements",
                json!({
                    "kind": "entry",
                    "occurred_at": "2026-10-15T12:00:00-03:00",
                    "lines": [{ "product_id": soybean["id"], "owner_id": api.joao, "harvest_id": harvest["id"], "quantity": 30_000_000 }]
                }),
            )
            .await;
        let id: Uuid = entry["id"].as_str().unwrap().parse().unwrap();
        sqlx::query(
            "UPDATE inventory.movements SET origin = 'ticket', origin_id = $1 WHERE id = $1",
        )
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
        (
            soybean["id"].clone(),
            harvest["id"].clone(),
            format!("/movements/{id}"),
        )
    }

    #[sqlx::test(migrations = false)]
    async fn undoing_a_used_entry_is_previewed_and_only_a_person_accepts_it(pool: PgPool) {
        let api = api(&pool).await;
        let (soybean, harvest, uri) = ticket_entry(&api, &pool).await;
        let withdraw = |quantity: i64| {
            let line = json!({ "product_id": soybean, "owner_id": api.joao, "harvest_id": harvest, "quantity": quantity });
            json!({ "kind": "exit", "occurred_at": "2026-10-16T12:00:00-03:00", "lines": [line] })
        };
        let exit = api.created("/movements", withdraw(27_000_000)).await;
        let (preview, accept) = (
            format!("{uri}/reversal-preview"),
            format!("{uri}/reversal-acceptance"),
        );
        let with = |token: &Value| Some(json!({ "preview_token": token }));

        let (status, shown) = api.owner(Method::GET, &preview, None).await;
        assert_eq!(status, StatusCode::OK, "{shown}");
        let token = shown["data"]["preview_token"].clone();
        assert!(token.is_string(), "{shown}");
        assert_eq!(
            shown,
            json!({ "data": {
                "used": true,
                "own_stock": false,
                "owner_name": "João da Silva",
                "product_name": "Soja",
                "category": "grain",
                "unit": "kilogram",
                "harvest_name": "Soja 2026/27",
                "entry_quantity": 30_000_000,
                "balance_now": 3_000_000,
                "balance_after": -27_000_000,
                "uses": [{
                    "movement_id": exit["id"],
                    "kind": "withdrawal",
                    "occurred_at": exit["occurred_at"],
                    "quantity": 27_000_000,
                    "description": "Retirada de Soja, João da Silva",
                    "purchase_id": null
                }],
                "uses_total": 1,
                "purchased_quantity": 0,
                "blockers": [],
                "can_accept": true,
                "who_can": ["ticket:update", "movement:create", "stock_balance:read"],
                "preview_token": token
            } })
        );

        let mut unknown = with(&token);
        unknown.as_mut().unwrap()["reason"] = json!("Peso errado");
        let (status, body) = api.owner(Method::POST, &accept, unknown).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        let key = || {
            Actor::integration(
                None,
                Uuid::now_v7(),
                api.company_id,
                [
                    "ticket:read",
                    "ticket:update",
                    "movement:create",
                    "stock_balance:read",
                ]
                .map(String::from)
                .into(),
            )
        };
        let (status, body) = api.call_as(key(), Method::GET, &preview, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["can_accept"], false);
        let (status, body) = api
            .call_as(key(), Method::POST, &accept, with(&token))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        let stranger = api.company(Uuid::now_v7());
        for (method, uri, body) in [
            (Method::GET, &preview, None),
            (Method::POST, &accept, with(&token)),
        ] {
            let (status, body) = stranger.owner(method, uri, body).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri} {body}");
        }

        api.created("/movements", withdraw(60_000)).await;
        let (status, body) = api.owner(Method::POST, &accept, with(&token)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["error"]["code"], "balance_changed");

        let (_, shown) = api.owner(Method::GET, &preview, None).await;
        let (status, body) = api
            .owner(Method::POST, &accept, with(&shown["data"]["preview_token"]))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        let accepted: Vec<i64> =
            sqlx::query_scalar("SELECT balance_after FROM inventory.entry_reversal_acceptances")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(accepted, [-27_060_000]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_month_or_harvest_is_shown_and_refuses_the_acceptance(pool: PgPool) {
        let months: Arc<FakeClosedMonths> = Arc::default();
        let api = api_with(&pool, months.clone()).await;
        let (_, harvest, uri) = ticket_entry(&api, &pool).await;
        let accept = async |api: &Api| {
            api.owner(
                Method::POST,
                &format!("{uri}/reversal-acceptance"),
                Some(json!({ "preview_token": "" })),
            )
            .await
        };
        let blockers = async |api: &Api| {
            let (_, shown) = api
                .owner(Method::GET, &format!("{uri}/reversal-preview"), None)
                .await;
            assert_eq!(shown["data"]["can_accept"], false, "{shown}");
            shown["data"]["blockers"].clone()
        };

        months.close(api.company_id, october());
        assert_eq!(
            blockers(&api).await,
            json!([{ "kind": "closed_month", "month": "2026-10", "harvest_id": null, "harvest_name": null }])
        );
        assert_closed(&accept(&api).await, None);

        let api = api.closing(&pool, harvest.as_str().unwrap().parse().unwrap());
        assert_eq!(
            blockers(&api).await,
            json!([{ "kind": "closed_harvest", "month": null, "harvest_id": harvest, "harvest_name": "Soja 2026/27" }])
        );
        let (status, body) = accept(&api).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(body["error"]["code"], "harvest_closing_in_force");
        assert_eq!(body["error"]["harvest_id"], harvest);
    }

    #[sqlx::test(migrations = false)]
    async fn the_owner_reads_the_old_exits_that_would_leave_the_oldest_harvest(pool: PgPool) {
        let api = api(&pool).await;
        let corn = api
            .created("/products", json!({ "name": "Milho", "category": "grain", "subcategory": "corn", "unit": "kilogram" }))
            .await;
        let mut harvests = Vec::new();
        for year in 2024..=2026 {
            let body = json!({ "name": format!("Milho {year}"), "crop": "corn", "starts_on": format!("{year}-01-01"), "ends_on": format!("{year}-12-31") });
            harvests.push(api.created("/harvests", body).await["id"].clone());
        }
        let (closed, old, current) = (&harvests[0], &harvests[1], &harvests[2]);
        let (joao, company) = (json!(api.joao), Value::Null);
        let moved = async |kind: &str, on: &str, owner: &Value, harvest: &Value, sacks: i64| {
            let line = json!({ "product_id": corn["id"], "owner_id": owner, "harvest_id": harvest, "quantity": sacks * 60_000 });
            let body = json!({ "kind": kind, "occurred_at": format!("{on}T12:00:00-03:00"), "lines": [line] });
            api.created("/movements", body).await["id"].clone()
        };
        moved("entry", "2024-03-01", &company, closed, 250).await;
        for (owner, before, now) in [(&joao, 300, 600), (&company, 1_000, 1_950)] {
            moved("entry", "2025-03-01", owner, old, before).await;
            moved("entry", "2026-03-01", owner, current, now).await;
        }
        let mut tickets = FakeExitTicketDirectory::default();
        let mut exits = Vec::new();
        for (code, owner, on, sacks) in [
            ("48101", &joao, "2026-10-02", 500),
            ("48115", &company, "2026-10-03", 600),
            ("48120", &company, "2026-10-04", 500),
            ("48130", &company, "2026-10-05", 400),
            ("48050", &company, "2026-10-06", 250),
        ] {
            let id = moved("exit", on, owner, current, sacks).await;
            let movement_id: Uuid = id.as_str().unwrap().parse().unwrap();
            sqlx::query(
                "UPDATE inventory.movements SET origin = 'ticket', origin_id = $1 WHERE id = $1",
            )
            .bind(movement_id)
            .execute(&pool)
            .await
            .unwrap();
            tickets = tickets.posted(api.company_id, movement_id, code);
            exits.push((code, id, owner, on, sacks));
        }
        let id_of = |value: &Value| -> Uuid { value.as_str().unwrap().parse().unwrap() };
        let mut sales = FakeSaleDirectory::default().in_contract(
            api.company_id,
            id_of(&exits[3].1),
            "901/2026",
            id_of(current),
        );
        for (_, id, _, _, sacks) in exits.iter().filter(|(_, _, owner, ..)| owner.is_null()) {
            let sale = FakeSale {
                harvest_id: id_of(current),
                product_id: id_of(&corn["id"]),
                quantity: sacks * 60_000,
                value: sacks * 1_000,
            };
            sales = sales.sold(api.company_id, id_of(id), sale);
        }
        let closings = FakeHarvestClosingDirectory::default().keeping(
            api.company_id,
            id_of(closed),
            id_of(&corn["id"]),
            240 * 60_000,
        );
        let partners = FakePartnerDirectory::default().with(api.company_id, api.joao, "João");
        let events = outbox_types(&pool).await;
        let old_exits = Api {
            router: old_exits_router(
                pool.clone(),
                OldExitDirectories {
                    partners: Arc::new(partners),
                    tickets: Arc::new(tickets),
                    sales: Arc::new(sales),
                    harvest_closings: Arc::new(closings),
                    closed_months: Arc::new(FakeClosedMonths::default()),
                },
            ),
            ..api
        };

        let (status, body) = old_exits
            .owner(Method::GET, "/movements/old-exits", None)
            .await;
        let (refused, _) = old_exits
            .call(
                Some(crate::PERMISSIONS),
                Method::GET,
                "/movements/old-exits",
                None,
            )
            .await;

        let place = |harvest: &Value| {
            let position = harvests.iter().position(|id| id == harvest).unwrap();
            (harvest.clone(), format!("Milho {}", 2024 + position))
        };
        let owner_name = |owner: &Value| {
            if owner.is_null() {
                Value::Null
            } else {
                json!("João")
            }
        };
        let exit = |position: usize, would_leave: &[(&Value, i64)]| {
            let (code, id, owner, on, sacks) = &exits[position];
            let portions: Vec<Value> = would_leave
                .iter()
                .map(|(harvest, sacks)| {
                    let (id, name) = place(harvest);
                    json!({ "harvest_id": id, "harvest_name": name, "quantity": sacks * 60_000 })
                })
                .collect();
            json!({
                "ticket_id": id,
                "ticket_code": code,
                "movement_id": id,
                "day": on,
                "product_id": corn["id"],
                "product_name": "Milho",
                "owner_id": owner,
                "owner_name": owner_name(owner),
                "quantity": sacks * 60_000,
                "harvest_id": current,
                "harvest_name": "Milho 2026",
                "would_leave": portions,
            })
        };
        type Pair = (i64, i64);
        let balance = |owner: &Value, harvest: &Value, sacks: Pair, sold: Option<Pair>| {
            let (id, name) = place(harvest);
            let (before, after) = sacks;
            let result = |sacks: i64| (sacks > 0).then_some(sacks * 1_000);
            json!({
                "product_id": corn["id"],
                "product_name": "Milho",
                "owner_id": owner,
                "owner_name": owner_name(owner),
                "harvest_id": id,
                "harvest_name": name,
                "before": before * 60_000,
                "after": after * 60_000,
                "sold_before": sold.map(|(before, _)| before * 60_000),
                "sold_after": sold.map(|(_, after)| after * 60_000),
                "gross_result_before": sold.and_then(|(before, _)| result(before)),
                "gross_result_after": sold.and_then(|(_, after)| result(after)),
            })
        };
        let kept = |exit: Value, reason: &str, fits: Value, contracts: Value| {
            json!({
                "exit": exit,
                "reason": reason,
                "fits": fits,
                "closed_harvest_id": null,
                "closed_harvest_name": null,
                "closed_month": null,
                "contracts": contracts,
            })
        };
        let mut held = kept(
            exit(4, &[(closed, 250)]),
            "closed_harvest",
            Value::Null,
            json!([]),
        );
        held["closed_harvest_id"] = closed.clone();
        held["closed_harvest_name"] = json!("Milho 2024");
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body,
            json!({ "data": {
                "change_count": 2,
                "changes": [exit(0, &[(old, 300), (current, 200)]), exit(1, &[(old, 600)])],
                "balances": [
                    balance(&company, old, (1_000, 400), Some((0, 600))),
                    balance(&company, current, (200, 800), Some((1_750, 1_150))),
                    balance(&joao, old, (300, 0), None),
                    balance(&joao, current, (100, 400), None),
                ],
                "closings": [{
                    "harvest_id": closed,
                    "harvest_name": "Milho 2024",
                    "product_id": corn["id"],
                    "product_name": "Milho",
                    "before": 240 * 60_000,
                    "after": 0,
                }],
                "kept_count": 3,
                "kept": [
                    kept(exit(2, &[]), "partial", json!(400 * 60_000), json!([])),
                    kept(
                        exit(3, &[(old, 400)]),
                        "contract",
                        Value::Null,
                        json!([{ "number": "901/2026", "harvest_id": current, "harvest_name": "Milho 2026" }]),
                    ),
                    held,
                ],
            } })
        );
        assert_eq!(refused, StatusCode::FORBIDDEN);
        assert_eq!(outbox_types(&pool).await, events, "it only reads");
    }
}
