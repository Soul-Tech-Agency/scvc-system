mod audit_company_data;
mod audit_payment_account_changes;
mod audit_stock_changes;
mod audit_tax_rule_history;
mod auth_integration_key_directory;
mod closed_harvests;
mod closed_months;
mod dashboard_catalog_options;
mod dashboard_company_data;
mod dashboard_evaluation_sources;
mod dashboard_saved_cards;
mod drying_company_data;
mod farming_company_data;
mod farming_field_directory;
mod farming_grain_merchant_tickets;
mod farming_planting_directory;
mod file_storage_pdf_store;
mod finance_company_data;
mod finance_contract_picker;
mod finance_contract_print_source;
mod finance_cost_directory;
mod finance_document_directory;
mod finance_expense_payment_directory;
mod finance_grain_debt_directory;
mod finance_harvest_closing_directory;
mod finance_operation_directory;
mod finance_partner_open_items;
mod finance_pay_directory;
mod finance_payroll_directory;
mod finance_planting_expenses;
mod finance_salary_directory;
mod finance_ticket_link_directory;
mod finance_undo_guard;
mod fiscal_company_data;
mod fiscal_note_directory;
mod fiscal_note_reader;
mod fiscal_note_supplies;
mod fiscal_pending_ports;
mod inventory_company_data;
mod inventory_harvest_catalog;
mod inventory_manual_exits;
mod inventory_product_catalog;
mod inventory_stock_directory;
mod monitoring_company_data;
mod party_assistant_company_directory;
mod party_auth_actor_directory;
mod party_company_data;
mod party_company_directory;
mod party_company_document;
mod party_company_link_directory;
mod party_company_print_source;
mod party_employee_history;
mod party_member_directory;
mod party_membership_directory;
mod party_owner_count;
mod party_owner_directory;
mod party_partner_details;
mod party_partner_directory;
mod party_partner_print_source;
mod party_recipient_directory;
mod party_user_directory;
mod payroll_company_data;
mod payroll_cost_center_directory;
mod printable_forms_company_data;
mod procurement_company_data;
mod procurement_purchase_request_directory;
mod staff_company_data;
mod staff_employee_directory;
mod staff_employee_links;
mod staff_payroll_employee_directory;
mod staff_salary_launch_directory;
mod tasks_company_data;
mod tasks_task_directory;
#[cfg(test)]
pub(crate) mod testing;
pub mod time_clock_limits;
mod weighing_company_data;
mod weighing_covered_tickets;
mod weighing_ticket_directory;
mod weighing_ticket_undo;

use std::sync::Arc;

use sqlx::PgPool;

pub use audit_company_data::AuditCompanyData;
pub use audit_payment_account_changes::AuditPaymentAccountChanges;
pub use audit_stock_changes::AuditStockChanges;
pub use audit_tax_rule_history::AuditTaxRuleHistory;
pub use auth_integration_key_directory::AuthIntegrationKeyDirectory;
pub use closed_harvests::InventoryFinanceClosedHarvests;
pub use closed_months::{FinanceClosedMonths, connections_apart};
pub use dashboard_catalog_options::DashboardCatalogOptions;
pub use dashboard_company_data::DashboardCompanyData;
pub use dashboard_evaluation_sources::DashboardEvaluationSources;
pub use dashboard_saved_cards::DashboardSavedCards;
pub use drying_company_data::DryingCompanyData;
pub use farming_company_data::FarmingCompanyData;
pub use farming_field_directory::FarmingFieldDirectory;
pub use farming_grain_merchant_tickets::FarmingGrainMerchantTickets;
pub use farming_planting_directory::FarmingPlantingDirectory;
pub use file_storage_pdf_store::FileStoragePdfStore;
pub use finance_company_data::{FinanceCompanyData, FinanceStatementsData};
pub use finance_contract_picker::FinanceContractPicker;
pub use finance_contract_print_source::FinanceContractPrintSource;
pub use finance_cost_directory::FinanceCostDirectory;
pub use finance_document_directory::FinanceDocumentDirectory;
pub use finance_expense_payment_directory::FinanceExpensePaymentDirectory;
pub use finance_grain_debt_directory::FinanceGrainDebtDirectory;
pub use finance_harvest_closing_directory::FinanceHarvestClosingDirectory;
pub use finance_operation_directory::FinanceOperationDirectory;
pub use finance_partner_open_items::FinancePartnerOpenItems;
pub use finance_pay_directory::FinancePayDirectory;
pub use finance_payroll_directory::FinancePayrollDirectory;
pub use finance_planting_expenses::FinancePlantingExpenses;
pub use finance_salary_directory::FinanceSalaryDirectory;
pub use finance_ticket_link_directory::FinanceTicketLinkDirectory;
pub use finance_undo_guard::FinanceUndoGuard;
pub use fiscal_company_data::FiscalCompanyData;
pub use fiscal_note_directory::FiscalNoteDirectory;
pub use fiscal_note_reader::FiscalNoteReader;
pub use fiscal_note_supplies::FiscalNoteSupplies;
pub use inventory_company_data::InventoryCompanyData;
pub use inventory_harvest_catalog::InventoryHarvestCatalog;
pub use inventory_manual_exits::InventoryManualExits;
pub use inventory_product_catalog::InventoryProductCatalog;
pub use inventory_stock_directory::InventoryStockDirectory;
pub use monitoring_company_data::MonitoringCompanyData;
pub use party_assistant_company_directory::PartyAssistantCompanyDirectory;
pub use party_auth_actor_directory::PartyAuthActorDirectory;
pub use party_company_data::PartyCompanyData;
pub use party_company_directory::PartyCompanyDirectory;
pub use party_company_document::PartyCompanyDocument;
pub use party_company_link_directory::PartyCompanyLinkDirectory;
pub use party_company_print_source::PartyCompanyPrintSource;
pub use party_employee_history::PartyEmployeeHistory;
pub use party_member_directory::PartyMemberDirectory;
pub use party_membership_directory::PartyMembershipDirectory;
pub use party_owner_count::PartyOwnerCount;
pub use party_owner_directory::PartyOwnerDirectory;
pub use party_partner_details::PartyPartnerDetails;
pub use party_partner_directory::PartyPartnerDirectory;
pub use party_partner_print_source::PartyPartnerPrintSource;
pub use party_recipient_directory::PartyRecipientDirectory;
pub use party_user_directory::PartyUserDirectory;
pub use payroll_company_data::PayrollCompanyData;
pub use payroll_cost_center_directory::PayrollCostCenterDirectory;
pub use printable_forms_company_data::PrintableFormsCompanyData;
pub use procurement_company_data::ProcurementCompanyData;
pub use procurement_purchase_request_directory::ProcurementPurchaseRequestDirectory;
pub use staff_company_data::StaffCompanyData;
pub use staff_employee_directory::StaffEmployeeDirectory;
pub use staff_employee_links::StaffEmployeeLinks;
pub use staff_payroll_employee_directory::StaffPayrollEmployeeDirectory;
pub use staff_salary_launch_directory::StaffSalaryLaunchDirectory;
pub use tasks_company_data::TasksCompanyData;
pub use tasks_task_directory::TasksTaskDirectory;
pub use weighing_company_data::WeighingCompanyData;
pub use weighing_covered_tickets::WeighingCoveredTickets;
pub use weighing_ticket_directory::WeighingTicketDirectory;
pub use weighing_ticket_undo::WeighingTicketUndo;

/// The purge asks inside its transaction, so `pool` is apart from the one it writes on (ADR 0045
/// R2.3).
pub fn partner_purge_guard(pool: &PgPool) -> party::PartnerPurgeGuard {
    party::PartnerPurgeGuard::new(
        Arc::new(InventoryStockDirectory::new(pool.clone())),
        Arc::new(FinancePartnerOpenItems::new(pool.clone())),
    )
}

pub fn fiscal_ports(pool: &PgPool) -> fiscal::FiscalPorts {
    fiscal_ports_with(pool, connections_apart(pool))
}

/// Fiscal asks finance, and weighing whether the note's ticket is in the stock, while a write of
/// its own holds a connection and the locks of both, so these questions share `apart`, connections
/// apart from those of `pool` (ADR 0045 R2.3). The search for what a note matches and the other
/// questions about a ticket, which no write asks under a lock, stay on `pool`.
pub fn fiscal_ports_with(pool: &PgPool, apart: PgPool) -> fiscal::FiscalPorts {
    fiscal::FiscalPorts {
        finance: Arc::new(FinanceOperationDirectory::new(apart.clone()).searching_on(pool.clone())),
        partners: Arc::new(PartyPartnerDetails::new(pool.clone())),
        companies: Arc::new(PartyCompanyDirectory::new(pool.clone())),
        products: Arc::new(InventoryProductCatalog::new(pool.clone())),
        tickets: Arc::new(
            WeighingTicketDirectory::new(pool.clone()).asking_under_lock_on(apart.clone()),
        ),
        documents: Arc::new(FinanceDocumentDirectory::new(pool.clone())),
        members: Arc::new(PartyMemberDirectory::new(pool.clone())),
        keys: Arc::new(AuthIntegrationKeyDirectory::new(pool.clone())),
        closed_months: Arc::new(FinanceClosedMonths::new(apart)),
    }
}

pub fn printable_forms_pdfs(
    file_storage: Arc<dyn shared_kernel::storage::FileStorage>,
) -> Arc<dyn printable_forms::PdfStore> {
    Arc::new(FileStoragePdfStore::new(file_storage))
}

pub fn printable_forms_ports(
    pool: &PgPool,
    file_storage: Arc<dyn shared_kernel::storage::FileStorage>,
) -> printable_forms::PrintableFormsPorts {
    printable_forms::PrintableFormsPorts {
        company_directory: Arc::new(PartyCompanyDirectory::new(pool.clone())),
        companies: Arc::new(PartyCompanyPrintSource::new(pool.clone())),
        partners: Arc::new(PartyPartnerPrintSource::new(pool.clone())),
        contracts: Arc::new(FinanceContractPrintSource::new(pool.clone())),
        contract_picker: Arc::new(FinanceContractPicker::new(pool.clone())),
        pdfs: printable_forms_pdfs(file_storage),
        members: Arc::new(PartyMemberDirectory::new(pool.clone())),
    }
}

pub fn company_data_sources(pool: &PgPool) -> Vec<Arc<dyn data_export::CompanyDataSource>> {
    vec![
        Arc::new(PartyCompanyData::new(pool.clone())),
        Arc::new(InventoryCompanyData::new(pool.clone())),
        Arc::new(WeighingCompanyData::new(pool.clone())),
        Arc::new(FinanceCompanyData::new(pool.clone())),
        Arc::new(FinanceStatementsData::new(pool.clone())),
        Arc::new(FiscalCompanyData::new(pool.clone())),
        Arc::new(ProcurementCompanyData::new(pool.clone())),
        Arc::new(TasksCompanyData::new(pool.clone())),
        Arc::new(FarmingCompanyData::new(pool.clone())),
        Arc::new(StaffCompanyData::new(pool.clone())),
        Arc::new(PayrollCompanyData::new(pool.clone())),
        Arc::new(DryingCompanyData::new(pool.clone())),
        Arc::new(MonitoringCompanyData::new(pool.clone())),
        Arc::new(PrintableFormsCompanyData::new(pool.clone())),
        Arc::new(DashboardCompanyData::new(pool.clone())),
        Arc::new(AuditCompanyData::new(pool.clone())),
    ]
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[sqlx::test]
    async fn only_the_question_under_the_tickets_lock_takes_the_connections_apart(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let apart = connections_apart(&pool);
        apart.close().await;
        let tickets = fiscal_ports_with(&pool, apart).tickets;
        let (company_id, id) = (Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(tickets.weighed(company_id, id).await.unwrap(), None);
        assert_eq!(tickets.vehicles(company_id, id).await.unwrap(), None);
        assert!(tickets.puts_in_stock(company_id, id).await.is_err());
    }

    #[sqlx::test]
    async fn the_company_data_sources_come_in_the_order_of_the_zip(pool: PgPool) {
        let folders: Vec<&str> = company_data_sources(&pool)
            .iter()
            .map(|source| source.folder())
            .collect();

        assert_eq!(
            folders,
            [
                "companhia",
                "estoque",
                "balanca",
                "financeiro",
                "financeiro",
                "fiscal",
                "compras_internas",
                "tarefas",
                "lavoura",
                "funcionarios",
                "folha",
                "secagem",
                "cameras",
                "formularios",
                "paineis",
                "auditoria"
            ]
        );
    }
}
