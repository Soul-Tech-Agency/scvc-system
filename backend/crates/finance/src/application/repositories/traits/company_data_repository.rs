use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyFinanceCounts {
    pub accounts: i64,
    pub transactions: i64,
    pub categories: i64,
    pub titles: i64,
    pub settlements: i64,
    pub contracts: i64,
    pub fixations: i64,
    pub contract_links: i64,
    pub purchases: i64,
    pub sales: i64,
    pub withdrawals: i64,
    pub company_withdrawals: i64,
    pub input_purchases: i64,
    pub board_prices: i64,
    pub freights: i64,
    pub settings: i64,
    pub withholding_taxes: i64,
    pub producer_withholdings: i64,
    pub monthly_withholdings: i64,
    pub brokerages: i64,
    pub commissions: i64,
    pub quality_standard_items: i64,
    pub contract_quality_items: i64,
    pub employee_payments: i64,
    pub repeating_salary_lines: i64,
    pub offsets: i64,
    pub barter_purchases: i64,
    pub contract_attachments: i64,
    pub contract_buyers: i64,
    pub partner_contracts: i64,
    pub partner_contract_attachments: i64,
    pub documents: i64,
    pub document_versions: i64,
    pub document_links: i64,
    pub document_satellites: i64,
    pub document_idempotency: i64,
    pub fiscal_notes: i64,
    pub write_idempotency: i64,
    /// ADR 0025: the links where the company is a side.
    pub sharing_links: i64,
    /// The offers on those links, of either company.
    pub account_offers: i64,
    /// The payment rows where the company is a side.
    pub intercompany_payments: i64,
    /// The refund rows where the company is a side.
    pub intercompany_refunds: i64,
    /// The "Não cobrar" pairs where the company is a side.
    pub intercompany_settlements: i64,
    pub service_contracts: i64,
    pub service_lines: i64,
    pub service_ticket_links: i64,
    pub service_statements: i64,
    pub service_statement_items: i64,
    pub service_contract_attachments: i64,
    pub withdrawal_waiver_allocations: i64,
    pub sale_allocations: i64,
    pub waiver_shortfall_charges: i64,
    pub waiver_shortfall_charge_reductions: i64,
    pub shareholder_reference_prices: i64,
    pub shareholder_bill_marks: i64,
    /// The sócios chosen for farms where the company is a side.
    pub shareholder_farms: i64,
    pub cards: i64,
    pub transaction_cards: i64,
    pub credit_cards: i64,
    pub card_bills: i64,
    pub card_entries: i64,
    pub card_bill_payments: i64,
    pub expense_refunds: i64,
    pub card_labels: i64,
    pub title_reimbursements: i64,
}

impl CompanyFinanceCounts {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[async_trait]
pub trait CompanyDataRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyFinanceCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;
}
