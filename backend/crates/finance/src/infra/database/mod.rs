pub mod account_repository;
pub mod allocations;
pub mod bank_statement_repository;
pub mod board_price_repository;
pub mod brokerage_repository;
pub mod card_account_reader;
pub mod card_repository;
pub mod cash_forecast_reader;
pub mod category_repository;
pub mod commission_repository;
pub mod company_data_repository;
pub mod company_withdrawal_repository;
pub mod competence;
#[cfg(test)]
mod contract_advance_tests;
mod contract_advances;
pub mod contract_attachment_repository;
pub mod contract_link_repository;
pub mod contract_print;
pub mod contract_repository;
pub mod credit_card_repository;
pub mod dashboard_chart_queries;
pub mod dashboard_queries;
pub mod document_repository;
pub mod employee_payment_repository;
mod expense_refunds;
pub mod expense_report_repository;
pub mod export;
mod figure_rules;
pub mod fiscal_note_titles;
pub mod fixation_repository;
pub mod freight_repository;
pub mod harvest_closing_repository;
pub mod input_purchase_repository;
pub mod installment_backfill;
pub mod intercompany_repository;
pub mod legacy_link;
pub mod month_close_repository;
pub mod monthly_withholding_repository;
pub mod old_exits;
pub mod paid_by_other_repository;
pub mod partner_contract_attachment_repository;
pub mod partner_contract_repository;
#[cfg(test)]
mod partner_credit_tests;
mod partner_credits;
pub mod payroll_queries;
mod payroll_records;
pub mod period_close_repository;
pub mod purchase_repository;
pub mod purchase_withholding_repository;
#[cfg(test)]
mod qa_payroll_queries_tests;
pub mod quality_standard_repository;
pub mod queries;
mod salary_lines;
pub mod sale_contracts;
pub mod sale_repository;
pub mod service_contract_attachment_repository;
pub mod service_contract_repository;
pub mod settings_repository;
pub mod settlement_repository;
pub mod shareholder_repository;
pub mod sharing_repository;
pub mod shortfall_charges;
pub mod statement_retention_repository;
#[cfg(test)]
mod stored_values_tests;
pub mod ticket_links;
pub mod title_repository;
pub mod transaction_repository;
pub mod undo_hold;
pub mod unit_of_work;
pub mod withdrawal_repository;
mod withholding_notices;
pub mod withholding_tax_repository;
pub mod write_idempotency_repository;

use std::sync::Arc;

use shared_kernel::{DomainError, RepositoryError};
use sqlx::PgPool;

use crate::application::usecases::Repositories;

const INBOX: &str = "finance.inbox";
const WRITE_IDEMPOTENCY: &str = "finance.write_idempotency";
const FOREIGN_KEY_VIOLATION: &str = "23503";

pub fn repositories(pool: &PgPool) -> Repositories {
    Repositories {
        accounts: Arc::new(account_repository::PgAccountRepository::new(pool.clone())),
        cards: Arc::new(card_repository::PgCardRepository::new(pool.clone())),
        credit_cards: Arc::new(credit_card_repository::PgCreditCardRepository::new(
            pool.clone(),
        )),
        paid_by_other: Arc::new(paid_by_other_repository::PgPaidByOtherRepository::new(
            pool.clone(),
        )),
        transactions: Arc::new(transaction_repository::PgTransactionRepository::new(
            pool.clone(),
        )),
        categories: Arc::new(category_repository::PgCategoryRepository::new(pool.clone())),
        titles: Arc::new(title_repository::PgTitleRepository::new(pool.clone())),
        settlements: Arc::new(settlement_repository::PgSettlementRepository::new(
            pool.clone(),
        )),
        board_prices: Arc::new(board_price_repository::PgBoardPriceRepository::new(
            pool.clone(),
        )),
        settings: Arc::new(settings_repository::PgSettingsRepository::new(pool.clone())),
        contracts: Arc::new(contract_repository::PgContractRepository::new(pool.clone())),
        contract_attachments: Arc::new(
            contract_attachment_repository::PgContractAttachmentRepository::new(pool.clone()),
        ),
        partner_contract_attachments: Arc::new(
            partner_contract_attachment_repository::PgPartnerContractAttachmentRepository::new(
                pool.clone(),
            ),
        ),
        fixations: Arc::new(fixation_repository::PgFixationRepository::new(pool.clone())),
        links: Arc::new(contract_link_repository::PgContractLinkRepository::new(
            pool.clone(),
        )),
        purchases: Arc::new(purchase_repository::PgPurchaseRepository::new(pool.clone())),
        fiscal_note_titles: Arc::new(fiscal_note_titles::PgFiscalNoteTitles::new(pool.clone())),
        sales: Arc::new(sale_repository::PgSaleRepository::new(pool.clone())),
        company_withdrawals: Arc::new(
            company_withdrawal_repository::PgCompanyWithdrawalRepository::new(pool.clone()),
        ),
        withdrawals: Arc::new(withdrawal_repository::PgWithdrawalRepository::new(
            pool.clone(),
        )),
        input_purchases: Arc::new(input_purchase_repository::PgInputPurchaseRepository::new(
            pool.clone(),
        )),
        employee_payments: Arc::new(
            employee_payment_repository::PgEmployeePaymentRepository::new(pool.clone()),
        ),
        freights: Arc::new(freight_repository::PgFreightRepository::new(pool.clone())),
        withholding_taxes: Arc::new(withholding_tax_repository::PgWithholdingTaxRepository::new(
            pool.clone(),
        )),
        monthly_withholdings: Arc::new(
            monthly_withholding_repository::PgMonthlyWithholdingRepository::new(pool.clone()),
        ),
        purchase_withholdings: Arc::new(
            purchase_withholding_repository::PgPurchaseWithholdingRepository::new(pool.clone()),
        ),
        brokerages: Arc::new(brokerage_repository::PgBrokerageRepository::new(
            pool.clone(),
        )),
        commissions: Arc::new(commission_repository::PgCommissionRepository::new(
            pool.clone(),
        )),
        quality_standards: Arc::new(
            quality_standard_repository::PgQualityStandardRepository::new(pool.clone()),
        ),
        harvest_closings: Arc::new(harvest_closing_repository::PgHarvestClosingRepository::new(
            pool.clone(),
        )),
        partner_contracts: Arc::new(
            partner_contract_repository::PgPartnerContractRepository::new(pool.clone()),
        ),
        service_contracts: Arc::new(
            service_contract_repository::PgServiceContractRepository::new(pool.clone()),
        ),
        service_contract_attachments: Arc::new(
            service_contract_attachment_repository::PgServiceContractAttachmentRepository::new(
                pool.clone(),
            ),
        ),
        documents: Arc::new(document_repository::PgDocumentRepository::new(pool.clone())),
        expense_report: Arc::new(expense_report_repository::PgExpenseReportRepository::new(
            pool.clone(),
        )),
        sharing: Arc::new(sharing_repository::PgSharingRepository::new(pool.clone())),
        shareholders: Arc::new(shareholder_repository::PgShareholderRepository::new(
            pool.clone(),
        )),
        competence: Arc::new(competence::PgCompetence::new(pool.clone())),
        write_idempotency: Arc::new(
            write_idempotency_repository::PgWriteIdempotencyRepository::new(pool.clone()),
        ),
        unit_of_work: Arc::new(unit_of_work::PgUnitOfWork::new(pool.clone())),
    }
}

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn write_error(error: sqlx::Error) -> RepositoryError {
    match error.as_database_error() {
        Some(database) if database.code().as_deref() == Some(FOREIGN_KEY_VIOLATION) => {
            RepositoryError::Conflict(database.constraint().unwrap_or("foreign_key").to_string())
        }
        _ => error.into(),
    }
}

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(format!("finance.{table}"))
}

#[cfg(test)]
mod account_opening_tests;
#[cfg(test)]
mod broker_load_back_tests;
#[cfg(test)]
mod card_account_migration_tests;
#[cfg(test)]
mod card_bill_explain_tests;
#[cfg(test)]
mod card_bill_guard_tests;
#[cfg(test)]
mod card_bill_migration_tests;
#[cfg(test)]
mod card_label_migration_tests;
#[cfg(test)]
mod card_tests;
#[cfg(test)]
mod commission_reversal_tests;
#[cfg(test)]
mod company_withdrawal_tests;
#[cfg(test)]
mod competence_tests;
#[cfg(test)]
mod contract_attachment_tests;
#[cfg(test)]
mod contract_buyer_tests;
#[cfg(test)]
mod contract_by_value_migration_tests;
#[cfg(test)]
mod contract_shortfall_migration_tests;
#[cfg(test)]
mod contract_shortfall_tests;
#[cfg(test)]
mod contract_without_quantity_tests;
#[cfg(test)]
mod dashboard_chart_queries_tests;
#[cfg(test)]
mod dashboard_queries_tests;
#[cfg(test)]
mod document_explain_tests;
#[cfg(test)]
pub(crate) mod document_tests;
#[cfg(test)]
mod encontro_tests;
#[cfg(test)]
mod expense_report_tests;
#[cfg(test)]
mod fiscal_note_title_tests;
#[cfg(test)]
mod grain_debt_tests;
#[cfg(test)]
mod input_delivery_tests;
#[cfg(test)]
mod input_purchase_note_tests;
#[cfg(test)]
mod intercompany_migration_tests;
#[cfg(test)]
mod intercompany_refund_migration_tests;
#[cfg(test)]
mod intercompany_settlement_migration_tests;
#[cfg(test)]
mod legacy_link_tests;
#[cfg(test)]
mod long_text_migration_tests;
#[cfg(test)]
mod not_charged_tests;
#[cfg(test)]
mod offset_purpose_migration_tests;
#[cfg(test)]
mod old_exits_tests;
#[cfg(test)]
mod partner_contract_tests;
#[cfg(test)]
mod partner_open_items_tests;
#[cfg(test)]
mod payable_payment_tests;
#[cfg(test)]
mod period_lock_tests;
#[cfg(test)]
mod purchase_balance_tests;
#[cfg(test)]
mod purchase_note_tests;
#[cfg(test)]
mod purchase_request_expense_tests;
#[cfg(test)]
mod qa_74_s2_settled_tests;
#[cfg(test)]
mod qa_salary_amount_tests;
#[cfg(test)]
mod refund_proof_tests;
#[cfg(test)]
mod reversal_purpose_migration_tests;
#[cfg(test)]
mod reversal_purpose_qa_tests;
#[cfg(test)]
mod salary_amount_tests;
#[cfg(test)]
mod salary_month_tests;
#[cfg(test)]
mod sale_allocation_read_tests;
#[cfg(test)]
mod sale_allocation_tests;
#[cfg(test)]
mod sale_split_tests;
#[cfg(test)]
mod scheduled_salary_intercompany_tests;
#[cfg(test)]
mod scheduled_salary_settled_tests;
#[cfg(test)]
mod service_contract_tests;
#[cfg(test)]
mod shareholder_fee_tests;
#[cfg(test)]
mod shareholder_tests;
#[cfg(test)]
mod sharing_tests;
#[cfg(test)]
mod shortfall_charge_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod title_reversal_pointer_qa_tests;
#[cfg(test)]
mod title_reversal_pointer_tests;
#[cfg(test)]
mod title_reversal_reader_tests;
#[cfg(test)]
mod transaction_correction_tests;
#[cfg(test)]
mod undone_bill_tests;
#[cfg(test)]
mod withdrawal_waiver_tests;

#[cfg(test)]
pub(crate) mod testing {
    use sqlx::PgPool;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    const LATEST: [(&str, &str, &str); 76] = [
        (
            "20261202100000",
            include_str!(
                "../../../migrations/20261202100000_add_withdrawal_waiver_allocations.up.sql"
            ),
            include_str!(
                "../../../migrations/20261202100000_add_withdrawal_waiver_allocations.down.sql"
            ),
        ),
        (
            "20261202100200",
            include_str!("../../../migrations/20261202100200_validate_waiver_constraints.up.sql"),
            include_str!("../../../migrations/20261202100200_validate_waiver_constraints.down.sql"),
        ),
        (
            "20261202100300",
            include_str!("../../../migrations/20261202100300_add_waiver_shortfall_charges.up.sql"),
            include_str!(
                "../../../migrations/20261202100300_add_waiver_shortfall_charges.down.sql"
            ),
        ),
        (
            "20261202100400",
            include_str!(
                "../../../migrations/20261202100400_validate_waiver_charge_constraints.up.sql"
            ),
            include_str!(
                "../../../migrations/20261202100400_validate_waiver_charge_constraints.down.sql"
            ),
        ),
        (
            "20261203100000",
            include_str!(
                "../../../migrations/20261203100000_add_shareholder_withdrawal_fee_exemption.up.sql"
            ),
            include_str!(
                "../../../migrations/20261203100000_add_shareholder_withdrawal_fee_exemption.down.sql"
            ),
        ),
        (
            "20261203100100",
            include_str!(
                "../../../migrations/20261203100100_validate_shareholder_fee_exemption.up.sql"
            ),
            include_str!(
                "../../../migrations/20261203100100_validate_shareholder_fee_exemption.down.sql"
            ),
        ),
        (
            "20261211100000",
            include_str!("../../../migrations/20261211100000_add_shareholder_position.up.sql"),
            include_str!("../../../migrations/20261211100000_add_shareholder_position.down.sql"),
        ),
        (
            "20261211120000",
            include_str!("../../../migrations/20261211120000_add_offsets_sale_company_fkey.up.sql"),
            include_str!(
                "../../../migrations/20261211120000_add_offsets_sale_company_fkey.down.sql"
            ),
        ),
        (
            "20261211120100",
            include_str!(
                "../../../migrations/20261211120100_validate_offsets_sale_company_fkey.up.sql"
            ),
            include_str!(
                "../../../migrations/20261211120100_validate_offsets_sale_company_fkey.down.sql"
            ),
        ),
        (
            "20261215100000",
            include_str!("../../../migrations/20261215100000_generalize_offsets.up.sql"),
            include_str!("../../../migrations/20261215100000_generalize_offsets.down.sql"),
        ),
        (
            "20261215100100",
            include_str!("../../../migrations/20261215100100_validate_offsets.up.sql"),
            include_str!("../../../migrations/20261215100100_validate_offsets.down.sql"),
        ),
        (
            "20261215100200",
            include_str!(
                "../../../migrations/20261215100200_add_offsets_not_charged_reason.up.sql"
            ),
            include_str!(
                "../../../migrations/20261215100200_add_offsets_not_charged_reason.down.sql"
            ),
        ),
        (
            "20261226100000",
            include_str!("../../../migrations/20261226100000_add_credit_cards_and_bills.up.sql"),
            include_str!("../../../migrations/20261226100000_add_credit_cards_and_bills.down.sql"),
        ),
        (
            "20261226100100",
            include_str!("../../../migrations/20261226100100_validate_credit_card_checks.up.sql"),
            include_str!("../../../migrations/20261226100100_validate_credit_card_checks.down.sql"),
        ),
        (
            "20261226100200",
            include_str!(
                "../../../migrations/20261226100200_read_card_bill_payment_documents.up.sql"
            ),
            include_str!(
                "../../../migrations/20261226100200_read_card_bill_payment_documents.down.sql"
            ),
        ),
        (
            "20261226100300",
            include_str!("../../../migrations/20261226100300_add_expense_refunds.up.sql"),
            include_str!("../../../migrations/20261226100300_add_expense_refunds.down.sql"),
        ),
        (
            "20261226100400",
            include_str!(
                "../../../migrations/20261226100400_add_card_labels_and_reimbursements.up.sql"
            ),
            include_str!(
                "../../../migrations/20261226100400_add_card_labels_and_reimbursements.down.sql"
            ),
        ),
        (
            "20261226100500",
            include_str!(
                "../../../migrations/20261226100500_validate_offsets_paid_by_other.up.sql"
            ),
            include_str!(
                "../../../migrations/20261226100500_validate_offsets_paid_by_other.down.sql"
            ),
        ),
        (
            "20261226100600",
            include_str!("../../../migrations/20261226100600_add_intercompany_refunds.up.sql"),
            include_str!("../../../migrations/20261226100600_add_intercompany_refunds.down.sql"),
        ),
        (
            "20261226100700",
            include_str!(
                "../../../migrations/20261226100700_validate_intercompany_refund_checks.up.sql"
            ),
            include_str!(
                "../../../migrations/20261226100700_validate_intercompany_refund_checks.down.sql"
            ),
        ),
        (
            "20261226100800",
            include_str!(
                "../../../migrations/20261226100800_restrict_bills_with_intercompany_payroll.up.sql"
            ),
            include_str!(
                "../../../migrations/20261226100800_restrict_bills_with_intercompany_payroll.down.sql"
            ),
        ),
        (
            "20270105120000",
            include_str!("../../../migrations/20270105120000_add_contracts_by_value.up.sql"),
            include_str!("../../../migrations/20270105120000_add_contracts_by_value.down.sql"),
        ),
        (
            "20270105120100",
            include_str!("../../../migrations/20270105120100_validate_contracts_by_value.up.sql"),
            include_str!("../../../migrations/20270105120100_validate_contracts_by_value.down.sql"),
        ),
        (
            "20270107120000",
            include_str!(
                "../../../migrations/20270107120000_add_contract_shortfall_charges.up.sql"
            ),
            include_str!(
                "../../../migrations/20270107120000_add_contract_shortfall_charges.down.sql"
            ),
        ),
        (
            "20270107120100",
            include_str!(
                "../../../migrations/20270107120100_validate_contract_shortfall_charges.up.sql"
            ),
            include_str!(
                "../../../migrations/20270107120100_validate_contract_shortfall_charges.down.sql"
            ),
        ),
        (
            "20270107140000",
            include_str!("../../../migrations/20270107140000_add_intercompany_settlements.up.sql"),
            include_str!(
                "../../../migrations/20270107140000_add_intercompany_settlements.down.sql"
            ),
        ),
        (
            "20270107140100",
            include_str!(
                "../../../migrations/20270107140100_validate_intercompany_settlements.up.sql"
            ),
            include_str!(
                "../../../migrations/20270107140100_validate_intercompany_settlements.down.sql"
            ),
        ),
        (
            "20270108120000",
            include_str!("../../../migrations/20270108120000_add_sale_allocation_origins.up.sql"),
            include_str!("../../../migrations/20270108120000_add_sale_allocation_origins.down.sql"),
        ),
        (
            "20270108120100",
            include_str!(
                "../../../migrations/20270108120100_validate_sale_allocation_origins.up.sql"
            ),
            include_str!(
                "../../../migrations/20270108120100_validate_sale_allocation_origins.down.sql"
            ),
        ),
        (
            "20270108130000",
            include_str!("../../../migrations/20270108130000_add_offsets_reversal_purpose.up.sql"),
            include_str!(
                "../../../migrations/20270108130000_add_offsets_reversal_purpose.down.sql"
            ),
        ),
        (
            "20270108130100",
            include_str!(
                "../../../migrations/20270108130100_validate_offsets_reversal_purpose.up.sql"
            ),
            include_str!(
                "../../../migrations/20270108130100_validate_offsets_reversal_purpose.down.sql"
            ),
        ),
        (
            "20270108140000",
            include_str!("../../../migrations/20270108140000_add_titles_reversal_pointer.up.sql"),
            include_str!("../../../migrations/20270108140000_add_titles_reversal_pointer.down.sql"),
        ),
        (
            "20270108140100",
            include_str!("../../../migrations/20270108140100_drop_titles_origin_key.up.sql"),
            include_str!("../../../migrations/20270108140100_drop_titles_origin_key.down.sql"),
        ),
        (
            "20270109120000",
            include_str!("../../../migrations/20270109120000_add_commission_reversals.up.sql"),
            include_str!("../../../migrations/20270109120000_add_commission_reversals.down.sql"),
        ),
        (
            "20270109120100",
            include_str!("../../../migrations/20270109120100_validate_commission_reversals.up.sql"),
            include_str!(
                "../../../migrations/20270109120100_validate_commission_reversals.down.sql"
            ),
        ),
        (
            "20270109130000",
            include_str!(
                "../../../migrations/20270109130000_add_sale_allocation_legacy_links.up.sql"
            ),
            include_str!(
                "../../../migrations/20270109130000_add_sale_allocation_legacy_links.down.sql"
            ),
        ),
        (
            "20270109130100",
            include_str!(
                "../../../migrations/20270109130100_add_sale_allocation_money_view.up.sql"
            ),
            include_str!(
                "../../../migrations/20270109130100_add_sale_allocation_money_view.down.sql"
            ),
        ),
        (
            "20270110110000",
            include_str!(
                "../../../migrations/20270110110000_add_commissions_inactive_origin_index.up.sql"
            ),
            include_str!(
                "../../../migrations/20270110110000_add_commissions_inactive_origin_index.down.sql"
            ),
        ),
        (
            "20270110120000",
            include_str!("../../../migrations/20270110120000_drop_commissions_origin_key.up.sql"),
            include_str!("../../../migrations/20270110120000_drop_commissions_origin_key.down.sql"),
        ),
        (
            "20270119120000",
            include_str!("../../../migrations/20270119120000_add_offsets_undone_reasons.up.sql"),
            include_str!("../../../migrations/20270119120000_add_offsets_undone_reasons.down.sql"),
        ),
        (
            "20270130100000",
            include_str!(
                "../../../migrations/20270130100000_add_commission_reversals_offset.up.sql"
            ),
            include_str!(
                "../../../migrations/20270130100000_add_commission_reversals_offset.down.sql"
            ),
        ),
        (
            "20270130100100",
            include_str!(
                "../../../migrations/20270130100100_validate_commission_reversals_offset.up.sql"
            ),
            include_str!(
                "../../../migrations/20270130100100_validate_commission_reversals_offset.down.sql"
            ),
        ),
        (
            "20270203100000",
            include_str!(
                "../../../migrations/20270203100000_add_intercompany_settlement_payments.up.sql"
            ),
            include_str!(
                "../../../migrations/20270203100000_add_intercompany_settlement_payments.down.sql"
            ),
        ),
        (
            "20270207100000",
            include_str!(
                "../../../migrations/20270207100000_add_offsets_contract_reopened_reason.up.sql"
            ),
            include_str!(
                "../../../migrations/20270207100000_add_offsets_contract_reopened_reason.down.sql"
            ),
        ),
        (
            "20270212100000",
            include_str!(
                "../../../migrations/20270212100000_add_offsets_encontro_company_idx.up.sql"
            ),
            include_str!(
                "../../../migrations/20270212100000_add_offsets_encontro_company_idx.down.sql"
            ),
        ),
        (
            "20270214100000",
            include_str!("../../../migrations/20270214100000_widen_long_texts.up.sql"),
            include_str!("../../../migrations/20270214100000_widen_long_texts.down.sql"),
        ),
        (
            "20270214100100",
            include_str!("../../../migrations/20270214100100_validate_long_texts.up.sql"),
            include_str!("../../../migrations/20270214100100_validate_long_texts.down.sql"),
        ),
        (
            "20270215100000",
            include_str!("../../../migrations/20270215100000_add_documents_refund.up.sql"),
            include_str!("../../../migrations/20270215100000_add_documents_refund.down.sql"),
        ),
        (
            "20270215100100",
            include_str!("../../../migrations/20270215100100_validate_documents_refund.up.sql"),
            include_str!("../../../migrations/20270215100100_validate_documents_refund.down.sql"),
        ),
        (
            "20270216100000",
            include_str!("../../../migrations/20270216100000_create_partner_credits.up.sql"),
            include_str!("../../../migrations/20270216100000_create_partner_credits.down.sql"),
        ),
        (
            "20270218100000",
            include_str!(
                "../../../migrations/20270218100000_add_harvest_closing_products_missing.up.sql"
            ),
            include_str!(
                "../../../migrations/20270218100000_add_harvest_closing_products_missing.down.sql"
            ),
        ),
        (
            "20270218110000",
            include_str!(
                "../../../migrations/20270218110000_create_harvest_closing_refused_tickets.up.sql"
            ),
            include_str!(
                "../../../migrations/20270218110000_create_harvest_closing_refused_tickets.down.sql"
            ),
        ),
        (
            "20270219100000",
            include_str!(
                "../../../migrations/20270219100000_widen_offsets_purpose_and_transactions_origin.up.sql"
            ),
            include_str!(
                "../../../migrations/20270219100000_widen_offsets_purpose_and_transactions_origin.down.sql"
            ),
        ),
        (
            "20270219100100",
            include_str!(
                "../../../migrations/20270219100100_validate_offsets_purpose_and_transactions_origin.up.sql"
            ),
            include_str!(
                "../../../migrations/20270219100100_validate_offsets_purpose_and_transactions_origin.down.sql"
            ),
        ),
        (
            "20270219110000",
            include_str!("../../../migrations/20270219110000_create_partner_credit_moves.up.sql"),
            include_str!("../../../migrations/20270219110000_create_partner_credit_moves.down.sql"),
        ),
        (
            "20270225100000",
            include_str!("../../../migrations/20270225100000_create_contract_advances.up.sql"),
            include_str!("../../../migrations/20270225100000_create_contract_advances.down.sql"),
        ),
        (
            "20270302100000",
            include_str!(
                "../../../migrations/20270302100000_add_withdrawals_covered_quantity.up.sql"
            ),
            include_str!(
                "../../../migrations/20270302100000_add_withdrawals_covered_quantity.down.sql"
            ),
        ),
        (
            "20270302100100",
            include_str!(
                "../../../migrations/20270302100100_validate_withdrawals_covered_quantity.up.sql"
            ),
            include_str!(
                "../../../migrations/20270302100100_validate_withdrawals_covered_quantity.down.sql"
            ),
        ),
        (
            "20270305100000",
            include_str!(
                "../../../migrations/20270305100000_add_offsets_withholding_left_month_reason.up.sql"
            ),
            include_str!(
                "../../../migrations/20270305100000_add_offsets_withholding_left_month_reason.down.sql"
            ),
        ),
        (
            "20270307100000",
            include_str!(
                "../../../migrations/20270307100000_add_commission_reversals_fixation_released.up.sql"
            ),
            include_str!(
                "../../../migrations/20270307100000_add_commission_reversals_fixation_released.down.sql"
            ),
        ),
        (
            "20270308100000",
            include_str!("../../../migrations/20270308100000_create_company_withdrawals.up.sql"),
            include_str!("../../../migrations/20270308100000_create_company_withdrawals.down.sql"),
        ),
        (
            "20270309100000",
            include_str!("../../../migrations/20270309100000_add_withholding_guides.up.sql"),
            include_str!("../../../migrations/20270309100000_add_withholding_guides.down.sql"),
        ),
        (
            "20270311100000",
            include_str!("../../../migrations/20270311100000_create_broker_debit_events.up.sql"),
            include_str!("../../../migrations/20270311100000_create_broker_debit_events.down.sql"),
        ),
        (
            "20270312100000",
            include_str!("../../../migrations/20270312100000_create_purchase_fiscal_notes.up.sql"),
            include_str!(
                "../../../migrations/20270312100000_create_purchase_fiscal_notes.down.sql"
            ),
        ),
        (
            "20270313100000",
            include_str!("../../../migrations/20270313100000_add_titles_machine.up.sql"),
            include_str!("../../../migrations/20270313100000_add_titles_machine.down.sql"),
        ),
        (
            "20270313110000",
            include_str!("../../../migrations/20270313110000_add_contracts_former_partners.up.sql"),
            include_str!(
                "../../../migrations/20270313110000_add_contracts_former_partners.down.sql"
            ),
        ),
        (
            "20270313120000",
            include_str!(
                "../../../migrations/20270313120000_add_input_purchase_items_package.up.sql"
            ),
            include_str!(
                "../../../migrations/20270313120000_add_input_purchase_items_package.down.sql"
            ),
        ),
        (
            "20270313130000",
            include_str!(
                "../../../migrations/20270313130000_add_harvest_closing_products_company_withdrawn.up.sql"
            ),
            include_str!(
                "../../../migrations/20270313130000_add_harvest_closing_products_company_withdrawn.down.sql"
            ),
        ),
        (
            "20270315100000",
            include_str!("../../../migrations/20270315100000_add_salary_advance_parts.up.sql"),
            include_str!("../../../migrations/20270315100000_add_salary_advance_parts.down.sql"),
        ),
        (
            "20270316100000",
            include_str!("../../../migrations/20270316100000_add_titles_origin_live_key.up.sql"),
            include_str!("../../../migrations/20270316100000_add_titles_origin_live_key.down.sql"),
        ),
        (
            "20270316110000",
            include_str!("../../../migrations/20270316110000_drop_titles_origin_active_key.up.sql"),
            include_str!(
                "../../../migrations/20270316110000_drop_titles_origin_active_key.down.sql"
            ),
        ),
        (
            "20270317100000",
            include_str!(
                "../../../migrations/20270317100000_add_purchase_withholding_parts.up.sql"
            ),
            include_str!(
                "../../../migrations/20270317100000_add_purchase_withholding_parts.down.sql"
            ),
        ),
        (
            "20270318100000",
            include_str!("../../../migrations/20270318100000_create_input_receipts.up.sql"),
            include_str!("../../../migrations/20270318100000_create_input_receipts.down.sql"),
        ),
        (
            "20270319100000",
            include_str!(
                "../../../migrations/20270319100000_create_input_purchase_fiscal_notes.up.sql"
            ),
            include_str!(
                "../../../migrations/20270319100000_create_input_purchase_fiscal_notes.down.sql"
            ),
        ),
        (
            "20270320100000",
            include_str!("../../../migrations/20270320100000_create_shareholder_farms.up.sql"),
            include_str!("../../../migrations/20270320100000_create_shareholder_farms.down.sql"),
        ),
        (
            "20270321100000",
            include_str!("../../../migrations/20270321100000_widen_guide_reversals.up.sql"),
            include_str!("../../../migrations/20270321100000_widen_guide_reversals.down.sql"),
        ),
    ];

    async fn run(pool: &PgPool, sql: &'static str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(pool)
            .await
            .unwrap();
    }

    /// Takes back, newest first, the migrations that build on older ones a test reverts.
    pub async fn revert_latest(pool: &PgPool) {
        revert_after(pool, "").await;
    }

    /// Takes back, newest first, the latest migrations numbered after `version`.
    pub async fn revert_after(pool: &PgPool, version: &str) {
        for (_, _, down) in LATEST.iter().rev().filter(|(number, ..)| *number > version) {
            run(pool, down).await;
        }
    }

    /// Applies again, oldest first, what `revert_latest` took back.
    pub async fn reapply_latest(pool: &PgPool) {
        reapply_after(pool, "").await;
    }

    /// Applies again, oldest first, the latest migrations numbered after `version`.
    pub async fn reapply_after(pool: &PgPool, version: &str) {
        for (_, up, _) in LATEST.iter().filter(|(number, ..)| *number > version) {
            run(pool, up).await;
        }
    }

    pub async fn outbox_types(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY event_type")
            .fetch_all(pool)
            .await
            .unwrap()
    }
}
