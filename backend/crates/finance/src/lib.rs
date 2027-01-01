mod application;
mod documents;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::fiscal_note_directory::{
    FiscalNoteDirectory, FiscalNoteRef, NoFiscalNotes, SaleNote,
};
pub use application::ports::fiscal_note_reader::{
    FiscalNoteReader, NoteForTitle, NoteMark, NoteOperationKind, NoteSale,
};
pub use application::ports::harvest_catalog::{HarvestCatalog, HarvestInfo};
pub use application::ports::member_directory::MemberDirectory;
pub use application::ports::owner_count::OwnerCount;
pub use application::ports::owner_directory::{FarmByCpf, OwnerDirectory};
pub use application::ports::partner_directory::{
    PartnerAccountHolder, PartnerBankAccount, PartnerDirectory, PartnerPaymentAccount, PartnerPix,
    PartnerSummary,
};
pub use application::ports::planting_directory::{MachineInfo, PlantingDirectory, PlantingInfo};
pub use application::ports::product_catalog::{ProductCatalog, ProductInfo, RecordedProductInfo};
pub use application::ports::purchase_request_directory::{
    PurchaseRequestDirectory, PurchaseRequestInfo,
};
pub use application::ports::salary_launch_directory::{SalaryLaunchDirectory, SalaryToLaunch};
pub use application::ports::saved_dashboard_cards::SavedDashboardCards;
pub use application::ports::stock_directory::{ClosedHarvest, GrainBalance, StockDirectory};
pub use application::ports::ticket_directory::{
    MAX_SERVICE_TICKET_PAGE, RefusedExit, ServiceTicketCursor, ServiceTicketInfo,
    ServiceTicketSearch, TicketDirectory, TicketInfo, TicketStockStatus,
};
pub use application::queries::board_price::BoardPriceInEffect;
pub use application::queries::category::{CategoryExpense, CategorySummary};
pub use application::queries::contract_print::{
    ContractForPrint, ContractPrintBrokerage, ContractPrintCommission, ContractPrintKind,
    ContractPrintModality, ContractPrintPick, ContractPrintPricing,
};
pub use application::queries::fiscal_note::{
    FiscalNotePurchase, FiscalNoteTitle, MAX_MATCHES, MatchQuery, MatchVisibility, OperationMatch,
};
pub use application::queries::operation::OperationKind;
pub use application::queries::partner_open_items::PartnerOpenItems;
pub use application::queries::payable_payment::{PayableExpense, PayablePayment};
pub use application::queries::planting::PlantingExpense;
pub use application::queries::sale::{
    SaleSummary, SaleSummaryFreight, SaleSummaryInstallment, SaleSummaryItem,
};
pub use application::queries::scheduled_salary::{SalaryPayment, ScheduledSalaryPayment};
pub use application::queries::settings::SettingsSummary;
pub use application::queries::ticket_link::{
    TicketCommercialLink, TicketCommercialLinkKind, TicketLinkContractKind, TicketLinkFixation,
    TicketLinkTitle, TicketLinkTitleRole,
};
pub use application::usecases::bank_statement::retention::StatementsPurgeReport;
pub use application::usecases::document::purge::PurgeReport as DocumentsPurgeReport;
pub use application::usecases::undo_check::{
    InputPurchaseHold, UndoAccounts, UndoTargets, UndoneInputPurchase,
};
pub use enterprise::value_objects::producer_grain::ProducerGrain;
pub use enterprise::value_objects::ticket_direction::TicketDirection;
pub use infra::database::contract_print::{find_contract_for_print, search_contracts_for_print};
pub use infra::database::export::{
    count_export_rows, export_company_page, export_sharing, export_statements_page,
};
pub use infra::database::fiscal_note_titles::{
    find_input_purchase_of_note, find_matching_operations, find_purchase_of_note,
    find_title_by_fiscal_invoice,
};
pub use infra::database::installment_backfill::{
    InstallmentBackfill, backfill_installment_companies, installments_without_company,
};
pub use infra::database::legacy_link::{
    LegacyLinkReport, LegacyLinkRun, LegacyLinking, legacy_link_report, link_legacy_money,
};
pub use infra::database::month_close_repository::{find_closed_months, find_live_month_closes};
pub use infra::database::old_exits::{
    HarvestSales, find_closing_stocks, find_results_with_sales_moved,
};
pub use infra::database::payroll_queries::{
    PayrollEmployeePayment, PayrollTitle, find_payroll_employee_payments, find_payroll_titles,
    find_unlinked_payroll_titles,
};
pub use infra::database::queries::{
    DocumentNoteRef, claim_sale_version, find_board_prices_in_effect, find_categories,
    find_category_expenses, find_category_expenses_without_payroll, find_closed_harvest_ids,
    find_document_by_access_key, find_employee_payment_partner_ids, find_general_expenses,
    find_harvests_with_closing_in_force, find_operation_ids, find_partner_open_items,
    find_pay_in_history, find_payable_payments, find_payroll_among, find_payroll_category_ids,
    find_payroll_record_ids, find_payroll_title_ids, find_planting_expenses,
    find_salary_payment_months, find_salary_payments_since, find_sale_titles_by_movement,
    find_sales, find_scheduled_salary_payment_states, find_settings, find_settlement_title_id,
    find_shareholder_ids, find_title_partner_id, has_payroll_titles,
};
pub use infra::database::sale_contracts::{SaleContractSummary, find_sale_contracts_by_movement};
pub use infra::database::ticket_links::{find_harvests_counting_ticket, ticket_commercial_links};
pub use infra::database::undo_hold::hold_undo;
pub use infra::events::{fiscal_note_subscriber, subscribers, withholding_competence_subscriber};
pub use infra::http::title_from_fiscal_note::{FiscalNoteTitlesApiDoc, fiscal_note_titles_router};
pub use infra::http::{
    ApiDoc, DocumentsApiDoc, NotChargedPreviewKey, StatementsApiDoc, attach_targets_router,
    card_preview_router, documents_router, intercompany_not_charged_router, not_charged_router,
    router, service_contracts_router, shareholder_router, sharing_router, statements_router,
    upload_prechecks, with_fiscal_notes, with_month_key, with_owner_directory,
    with_salary_launches, with_staged_uploads, withholdings_router,
};

/// Asked before the stock undoes an operation: 422 `sale_invoiced` while a sale has a live NF-e, and
/// `title_has_settlements` while one of the targets still has money (user, 2026-12-29). It reads as
/// `actor` and writes nothing. The answer goes to `hold_undo`, inside the stock's transaction.
pub async fn check_undo(
    pool: &sqlx::PgPool,
    notes: &dyn FiscalNoteDirectory,
    actor: &shared_kernel::Actor,
    targets: &UndoTargets,
) -> Result<UndoAccounts, shared_kernel::UseCaseError> {
    application::usecases::undo_check::check_undo(
        &infra::database::repositories(pool),
        notes,
        actor,
        targets,
    )
    .await
}

#[doc(hidden)]
pub fn parse_statement_for_fuzzing(bytes: &[u8]) -> bool {
    enterprise::statement::ofx::parse(bytes).is_ok()
}

/// The daily "Expired documents" job (ADR 0016 Decision 4, H2), run by `app` as `System`
/// under its advisory lock at 03:00 Brasília (slice S3). `today` is Brasília's date.
pub async fn purge_expired_documents(
    pool: &sqlx::PgPool,
    file_storage: std::sync::Arc<dyn shared_kernel::storage::FileStorage>,
    actor: &shared_kernel::Actor,
    today: chrono::NaiveDate,
) -> Result<DocumentsPurgeReport, shared_kernel::UseCaseError> {
    application::usecases::document::purge::PurgeExpiredDocumentsUseCase::new(
        std::sync::Arc::new(
            infra::database::document_repository::PgDocumentRepository::new(pool.clone()),
        ),
        std::sync::Arc::new(
            infra::database::write_idempotency_repository::PgWriteIdempotencyRepository::new(
                pool.clone(),
            ),
        ),
        file_storage,
    )
    .handle(actor, today)
    .await
}

/// The daily statements' retention job (ADR 0045 D5, R2.4, R2.9 F6), run by `app` as `System`.
/// It takes no period key and sets no bypass (Q-19). `today` is Brasília's date.
pub async fn purge_expired_statements(
    pool: &sqlx::PgPool,
    actor: &shared_kernel::Actor,
    today: chrono::NaiveDate,
) -> Result<StatementsPurgeReport, shared_kernel::UseCaseError> {
    application::usecases::bank_statement::retention::PurgeExpiredStatementsUseCase::new(
        std::sync::Arc::new(
            infra::database::statement_retention_repository::PgStatementRetentionRepository::new(
                pool.clone(),
            ),
        ),
        application::usecases::bank_statement::retention::PURGE_BUDGET,
    )
    .handle(
        actor,
        application::usecases::bank_statement::retention::PurgeExpiredStatementsRequest { today },
    )
    .await
    .map(|response| response.data)
}

/// Prices up to 100 loads of contracts at the lousa that still wait although one is in effect at
/// their moment (#149), run by `app` as `System` in a daily job. Answers how many it priced.
#[allow(clippy::too_many_arguments)]
pub async fn price_waiting_loads(
    pool: &sqlx::PgPool,
    actor: &shared_kernel::Actor,
    partners: std::sync::Arc<dyn PartnerDirectory>,
    products: std::sync::Arc<dyn ProductCatalog>,
    harvests: std::sync::Arc<dyn HarvestCatalog>,
    tickets: std::sync::Arc<dyn TicketDirectory>,
    stock: std::sync::Arc<dyn StockDirectory>,
    members: std::sync::Arc<dyn MemberDirectory>,
    plantings: std::sync::Arc<dyn PlantingDirectory>,
    purchase_requests: std::sync::Arc<dyn PurchaseRequestDirectory>,
) -> Result<usize, shared_kernel::UseCaseError> {
    application::usecases::sale::price_waiting::PriceWaitingLoadsUseCase::new(
        infra::database::repositories(pool),
        application::usecases::Ports {
            partners,
            products,
            harvests,
            tickets,
            stock,
            members,
            plantings,
            purchase_requests,
        },
    )
    .handle(
        actor,
        application::usecases::sale::price_waiting::PriceWaitingLoadsRequest,
    )
    .await
    .map(|response| response.data)
}

pub const PERMISSIONS: &[&str] = &[
    "account:create",
    "account:read",
    "account:update",
    "account:delete",
    "transaction:create",
    "transaction:read",
    "transaction:update",
    "transaction:delete",
    "title:create",
    "title:read",
    "title:update",
    "title:delete",
    "title_without_salary:read",
    "salary:read",
    "settlement:create",
    "settlement:read",
    "settlement:update",
    "settlement:delete",
    "contract:create",
    "contract:read",
    "contract:update",
    "contract:delete",
    "fixation:create",
    "fixation:read",
    "fixation:delete",
    "contract_link:create",
    "contract_link:read",
    "contract_link:update",
    "contract_link:delete",
    "purchase:create",
    "purchase:read",
    "purchase:update",
    "sale:read",
    "sale:update",
    "board_price:create",
    "board_price:read",
    "board_price:delete",
    "freight:create",
    "freight:read",
    "freight:update",
    "freight:delete",
    "withdrawal:read",
    "withdrawal:update",
    "input_purchase:create",
    "input_purchase:read",
    "input_receipt:create",
    "category:create",
    "category:read",
    "category:update",
    "category:delete",
    "finance_report:read",
    "withholding_tax:create",
    "withholding_tax:read",
    "withholding_tax:update",
    "withholding_tax:delete",
    "commission:read",
    "quality_standard:read",
    "quality_standard:update",
    "employee_payment:create",
    "employee_payment:read",
    "employee_payment:delete",
    "receiving_capacity:read",
    "harvest_closing:create",
    "partner_contract:read",
    "partner_contract:create",
    "partner_contract:update",
    "shared_account:use",
    "service_contract:create",
    "service_contract:read",
    "service_contract:update",
    "service_contract:delete",
    "service_statement:create",
    "service_statement:read",
    "service_statement:delete",
    "shareholder_account:read",
    "shareholder_account:post",
    "bank_statement:create",
    "bank_statement:reconcile",
    "price:negotiate",
];

/// ADR 0025 D1.2, ADR 0042 D8.1: only an owner grants these (party's member register and update; integration
/// keys never carry them).
pub use shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS;

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

/// ADR 0034 D2: the service contracts' router serves grain merchants only.
pub const SERVICE_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

/// ADR 0042 D8.1: the sócio's position serves grain merchants only (#128 Q-8 default).
pub const SHAREHOLDER_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

/// The withheld taxes' router serves grain merchants only (user, 2026-12-29): a farm is withheld
/// from, it doesn't withhold.
pub const WITHHOLDING_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

pub use enterprise::value_objects::category_kind::CategoryKind;
pub use enterprise::value_objects::title_kind::TitleKind;
pub use infra::database::dashboard_chart_queries::{
    AccountBalance, AccountMonth, AccountMonths, CategoryAmount, CategoryMonths, CategoryOpen,
    OpenByDue, OpenSchedule, PartnerAmount, find_account_balances, find_account_months,
    find_board_prices_by_month, find_bought_by_producer, find_categories_by_month,
    find_category_by_month, find_input_purchases_by_month, find_open_by_due, find_open_by_partner,
    find_paid_by_partner, find_payable_by_category, find_sold_by_buyer, find_totals_of_plantings,
    find_trades_by_month, find_withdrawn_by_month,
};
pub use infra::database::dashboard_queries::{
    AccountName, AccountProblem, CategoryName, ContractOpenQuantities, DashboardTitleTotals,
    HarvestTradeTotals, InterestAndDiscountTotals, ReceivingCapacityTotals, ThirdPartyBalance,
    TitleAmounts, TradedTotals, count_unsigned_contracts, find_account_balance_total,
    find_account_names, find_cards_owed_total, find_category_names, find_contract_open_quantities,
    find_harvest_trade_totals, find_interest_and_discounts, find_receiving_capacity_totals,
    find_title_totals, has_credit_card,
};

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;
    use sqlx::PgPool;

    use super::*;

    #[test]
    fn exports_exactly_the_permissions_the_module_doc_lists() {
        assert_eq!(
            PERMISSIONS,
            [
                "account:create",
                "account:read",
                "account:update",
                "account:delete",
                "transaction:create",
                "transaction:read",
                "transaction:update",
                "transaction:delete",
                "title:create",
                "title:read",
                "title:update",
                "title:delete",
                "title_without_salary:read",
                "salary:read",
                "settlement:create",
                "settlement:read",
                "settlement:update",
                "settlement:delete",
                "contract:create",
                "contract:read",
                "contract:update",
                "contract:delete",
                "fixation:create",
                "fixation:read",
                "fixation:delete",
                "contract_link:create",
                "contract_link:read",
                "contract_link:update",
                "contract_link:delete",
                "purchase:create",
                "purchase:read",
                "purchase:update",
                "sale:read",
                "sale:update",
                "board_price:create",
                "board_price:read",
                "board_price:delete",
                "freight:create",
                "freight:read",
                "freight:update",
                "freight:delete",
                "withdrawal:read",
                "withdrawal:update",
                "input_purchase:create",
                "input_purchase:read",
                "input_receipt:create",
                "category:create",
                "category:read",
                "category:update",
                "category:delete",
                "finance_report:read",
                "withholding_tax:create",
                "withholding_tax:read",
                "withholding_tax:update",
                "withholding_tax:delete",
                "commission:read",
                "quality_standard:read",
                "quality_standard:update",
                "employee_payment:create",
                "employee_payment:read",
                "employee_payment:delete",
                "receiving_capacity:read",
                "harvest_closing:create",
                "partner_contract:read",
                "partner_contract:create",
                "partner_contract:update",
                "shared_account:use",
                "service_contract:create",
                "service_contract:read",
                "service_contract:update",
                "service_contract:delete",
                "service_statement:create",
                "service_statement:read",
                "service_statement:delete",
                "shareholder_account:read",
                "shareholder_account:post",
                "bank_statement:create",
                "bank_statement:reconcile",
                "price:negotiate",
            ]
        );
    }

    #[test]
    fn the_owner_granted_permissions_of_this_module_are_in_its_catalog() {
        for permission in [
            "shared_account:use",
            "shareholder_account:read",
            "shareholder_account:post",
            "withholding_tax:create",
            "withholding_tax:update",
            "withholding_tax:delete",
        ] {
            assert!(
                OWNER_GRANTED_PERMISSIONS.contains(&permission),
                "{permission}"
            );
            assert!(PERMISSIONS.contains(&permission), "{permission}");
        }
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
    fn serves_both_company_kinds() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    #[test]
    fn the_service_contracts_serve_grain_merchants_only() {
        assert_eq!(SERVICE_COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[test]
    fn the_shareholder_position_serves_grain_merchants_only() {
        assert_eq!(SHAREHOLDER_COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[test]
    fn the_withheld_taxes_serve_grain_merchants_only() {
        assert_eq!(WITHHOLDING_COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_finance_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('finance._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("finance._sqlx_migrations"));
    }
}
