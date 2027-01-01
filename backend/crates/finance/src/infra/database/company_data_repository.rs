use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataRepository, CompanyFinanceCounts,
};

const REFUND_ROWS_GONE: &str = "DELETE FROM finance.intercompany_refunds
     WHERE (account_company_id = $1 AND expense_company_id IS NULL)
        OR (expense_company_id = $1 AND account_company_id IS NULL)";
const REFUND_ACCOUNT_SIDE: &str = "UPDATE finance.intercompany_refunds
     SET account_company_id = NULL, account_transaction_id = NULL, account_reduction_id = NULL,
         account_payable_id = NULL
     WHERE account_company_id = $1";
const REFUND_EXPENSE_SIDE: &str = "UPDATE finance.intercompany_refunds
     SET expense_company_id = NULL, expense_refund_id = NULL, expense_reduction_id = NULL,
         expense_receivable_id = NULL
     WHERE expense_company_id = $1";
const PAIR_ROWS_GONE: &str = "DELETE FROM finance.intercompany_settlements
     WHERE (initiator_company_id = $1 AND counterpart_company_id IS NULL)
        OR (counterpart_company_id = $1 AND initiator_company_id IS NULL)";
const PAIR_INITIATOR_SIDE: &str = "UPDATE finance.intercompany_settlements
     SET initiator_company_id = NULL, initiator_record_id = NULL, link_id = NULL
     WHERE initiator_company_id = $1";
const PAIR_COUNTERPART_SIDE: &str = "UPDATE finance.intercompany_settlements
     SET counterpart_company_id = NULL, counterpart_record_id = NULL, link_id = NULL
     WHERE counterpart_company_id = $1";
const PAYMENT_ROWS_GONE: &str = "DELETE FROM finance.intercompany_payments
     WHERE (account_company_id = $1 AND expense_company_id IS NULL)
        OR (expense_company_id = $1 AND account_company_id IS NULL)";
const PAYMENT_ACCOUNT_SIDE: &str = "UPDATE finance.intercompany_payments
     SET account_company_id = NULL, account_id = NULL, transaction_id = NULL,
         receivable_title_id = NULL, link_id = NULL
     WHERE account_company_id = $1";
const PAYMENT_EXPENSE_SIDE: &str = "UPDATE finance.intercompany_payments
     SET expense_company_id = NULL, settlement_id = NULL, payable_title_id = NULL, link_id = NULL
     WHERE expense_company_id = $1";

const PAYMENT_PAYROLL_KEPT: &str = "UPDATE finance.intercompany_payments pay SET payroll = true
     FROM finance.settlements s
     JOIN finance.payroll_titles p ON p.title_id = s.title_id AND p.company_id = s.company_id
     WHERE pay.expense_company_id = $1 AND s.company_id = $1 AND s.id = pay.settlement_id
       AND pay.payroll IS FALSE";

const PURGE_ORDER: [&str; 125] = [
    // ADR 0025 S1-B (Delta 4 D4.3): the company's payment rows locked first, in id order, so the
    // purges of both sides and a reversal take them in one order.
    "SELECT id FROM finance.intercompany_payments
     WHERE expense_company_id = $1 OR account_company_id = $1 ORDER BY id FOR UPDATE",
    // ADR 0042 D5.8: then the pairs where the company is a side, as a pair's reversal takes them.
    "SELECT id FROM finance.intercompany_settlements
     WHERE initiator_company_id = $1 OR counterpart_company_id = $1 ORDER BY id FOR UPDATE",
    PAYMENT_PAYROLL_KEPT,
    // ADR 0025 (DBA Addendum 2): the links where the company is a side first; their offers, of
    // either company, follow by the link's cascade; never offers, then links; before the accounts.
    "SELECT id FROM finance.sharing_links WHERE low_company_id = $1 OR high_company_id = $1
     ORDER BY id FOR UPDATE",
    "DELETE FROM finance.sharing_links WHERE low_company_id = $1 OR high_company_id = $1",
    // ADR 0053 D4: the company's credit cards, by id, before the first row that hangs on them.
    "SELECT card_id FROM finance.credit_cards WHERE company_id = $1 ORDER BY card_id FOR UPDATE",
    // ADR 0016 M1: the documents first, before settlements and titles; categories stay last.
    "DELETE FROM finance.write_idempotency WHERE company_id = $1",
    "DELETE FROM finance.document_idempotency WHERE company_id = $1",
    "DELETE FROM finance.document_links WHERE company_id = $1",
    "DELETE FROM finance.document_invoices WHERE company_id = $1",
    "DELETE FROM finance.document_boletos WHERE company_id = $1",
    "DELETE FROM finance.document_payment_proofs WHERE company_id = $1",
    "DELETE FROM finance.document_receipts WHERE company_id = $1",
    "DELETE FROM finance.document_versions WHERE company_id = $1",
    "DELETE FROM finance.documents WHERE company_id = $1",
    "DELETE FROM finance.fiscal_notes WHERE company_id = $1",
    "DELETE FROM finance.harvest_closing_refused_tickets t USING finance.harvest_closings c
     WHERE t.closing_id = c.id AND c.company_id = $1",
    "DELETE FROM finance.harvest_closing_tickets t USING finance.harvest_closings c
     WHERE t.closing_id = c.id AND c.company_id = $1",
    "DELETE FROM finance.harvest_closing_owners o USING finance.harvest_closings c
     WHERE o.closing_id = c.id AND c.company_id = $1",
    "DELETE FROM finance.harvest_closing_products p USING finance.harvest_closings c
     WHERE p.closing_id = c.id AND c.company_id = $1",
    "DELETE FROM finance.harvest_closings WHERE company_id = $1",
    "DELETE FROM finance.settlement_commissions WHERE company_id = $1",
    "DELETE FROM finance.partner_credit_moves WHERE company_id = $1",
    "DELETE FROM finance.partner_credits WHERE company_id = $1",
    "DELETE FROM finance.contract_advance_moves WHERE company_id = $1",
    "DELETE FROM finance.contract_advances WHERE company_id = $1",
    "DELETE FROM finance.settlements WHERE company_id = $1",
    "DELETE FROM finance.offset_card_labels WHERE company_id = $1",
    "DELETE FROM finance.broker_debit_events WHERE company_id = $1",
    "DELETE FROM finance.broker_debit_proposals WHERE company_id = $1",
    "DELETE FROM finance.commission_reversals WHERE company_id = $1",
    "DELETE FROM finance.offsets WHERE company_id = $1",
    "DELETE FROM finance.card_labels WHERE company_id = $1",
    "DELETE FROM finance.barter_purchases WHERE company_id = $1",
    "DELETE FROM finance.statement_auto_exclusions WHERE company_id = $1",
    "DELETE FROM finance.statement_match_transactions WHERE company_id = $1",
    "DELETE FROM finance.statement_match_lines WHERE company_id = $1",
    "DELETE FROM finance.statement_matches WHERE company_id = $1",
    "DELETE FROM finance.bank_statement_lines WHERE company_id = $1",
    "DELETE FROM finance.bank_statements WHERE company_id = $1",
    "DELETE FROM finance.bank_statement_files WHERE company_id = $1",
    "DELETE FROM finance.account_close_settings WHERE company_id = $1",
    "DELETE FROM finance.month_close_marks WHERE company_id = $1",
    "DELETE FROM finance.month_closes WHERE company_id = $1",
    "DELETE FROM finance.account_period_closes WHERE company_id = $1",
    "DELETE FROM finance.transaction_cards WHERE company_id = $1",
    "DELETE FROM finance.expense_refunds WHERE company_id = $1",
    "DELETE FROM finance.card_bill_payments WHERE company_id = $1",
    "DELETE FROM finance.card_carries WHERE company_id = $1",
    "DELETE FROM finance.card_installments WHERE company_id = $1",
    "DELETE FROM finance.card_entries WHERE company_id = $1",
    "DELETE FROM finance.card_bills WHERE company_id = $1",
    "DELETE FROM finance.credit_card_terms WHERE company_id = $1",
    "DELETE FROM finance.credit_cards WHERE company_id = $1",
    "DELETE FROM finance.transactions WHERE company_id = $1",
    "DELETE FROM finance.waiver_shortfall_charge_reductions WHERE company_id = $1",
    "DELETE FROM finance.waiver_shortfall_charges WHERE company_id = $1",
    "DELETE FROM finance.sale_allocation_legacy_links WHERE company_id = $1",
    // installments_title_company_fkey (composite, NO ACTION): children before the titles.
    "DELETE FROM finance.installments WHERE company_id = $1",
    "DELETE FROM finance.shareholder_bill_marks WHERE company_id = $1",
    "DELETE FROM finance.title_reimbursements WHERE company_id = $1",
    "DELETE FROM finance.titles WHERE company_id = $1",
    // D4.3 step 3, after the settlements that reference the rows: a row whose other side is
    // already gone is deleted; the others lose this company's side and the link.
    PAIR_ROWS_GONE,
    PAIR_INITIATOR_SIDE,
    PAIR_COUNTERPART_SIDE,
    REFUND_ROWS_GONE,
    REFUND_ACCOUNT_SIDE,
    REFUND_EXPENSE_SIDE,
    PAYMENT_ROWS_GONE,
    PAYMENT_ACCOUNT_SIDE,
    PAYMENT_EXPENSE_SIDE,
    "DELETE FROM finance.commissions WHERE company_id = $1",
    "DELETE FROM finance.brokerages WHERE company_id = $1",
    "DELETE FROM finance.sale_items i USING finance.sales s
     WHERE i.sale_id = s.id AND s.company_id = $1",
    "DELETE FROM finance.sale_allocations WHERE company_id = $1",
    "DELETE FROM finance.sales WHERE company_id = $1",
    "DELETE FROM finance.withholding_notices WHERE company_id = $1",
    "DELETE FROM finance.purchase_fiscal_notes WHERE company_id = $1",
    "DELETE FROM finance.purchases WHERE company_id = $1",
    "DELETE FROM finance.monthly_withholdings WHERE company_id = $1",
    "DELETE FROM finance.producer_withholdings WHERE company_id = $1",
    "DELETE FROM finance.withholding_taxes WHERE company_id = $1",
    "DELETE FROM finance.fixations WHERE company_id = $1",
    "DELETE FROM finance.contract_links WHERE company_id = $1",
    "DELETE FROM finance.contract_quality_items WHERE company_id = $1",
    "DELETE FROM finance.contract_attachments WHERE company_id = $1",
    "DELETE FROM finance.contract_buyers WHERE company_id = $1",
    "DELETE FROM finance.contracts WHERE company_id = $1",
    "DELETE FROM finance.partner_contract_attachments WHERE company_id = $1",
    "DELETE FROM finance.withdrawal_waiver_allocations WHERE company_id = $1",
    "DELETE FROM finance.withdrawals WHERE company_id = $1",
    "DELETE FROM finance.company_withdrawals WHERE company_id = $1",
    "DELETE FROM finance.service_statement_items WHERE company_id = $1",
    "DELETE FROM finance.service_ticket_links WHERE company_id = $1",
    "DELETE FROM finance.service_statements WHERE company_id = $1",
    "DELETE FROM finance.service_contract_attachments WHERE company_id = $1",
    "DELETE FROM finance.service_lines WHERE company_id = $1",
    "DELETE FROM finance.service_contracts WHERE company_id = $1",
    "DELETE FROM finance.partner_contracts WHERE company_id = $1",
    "DELETE FROM finance.input_purchase_closings WHERE company_id = $1",
    "DELETE FROM finance.input_receipts WHERE company_id = $1",
    "DELETE FROM finance.input_purchase_fiscal_notes WHERE company_id = $1",
    "DELETE FROM finance.input_purchases WHERE company_id = $1",
    "DELETE FROM finance.salary_advance_parts WHERE company_id = $1",
    "DELETE FROM finance.employee_payments WHERE company_id = $1",
    "DELETE FROM finance.repeating_salary_lines WHERE company_id = $1",
    "DELETE FROM finance.freights WHERE company_id = $1",
    "DELETE FROM finance.board_prices WHERE company_id = $1",
    "DELETE FROM finance.shareholder_reference_prices WHERE company_id = $1",
    "DELETE FROM finance.quality_standard_items WHERE company_id = $1",
    "DELETE FROM finance.cards WHERE company_id = $1",
    "DELETE FROM finance.accounts WHERE company_id = $1",
    "DELETE FROM finance.categories WHERE company_id = $1",
    "DELETE FROM finance.settings_shareholders WHERE company_id = $1",
    "DELETE FROM finance.shareholder_farms WHERE company_id = $1 OR farm_company_id = $1",
    "DELETE FROM finance.settings WHERE company_id = $1",
    // D4.3 step 6: the sweep, for a payment committed during the purge.
    PAIR_ROWS_GONE,
    PAIR_INITIATOR_SIDE,
    PAIR_COUNTERPART_SIDE,
    REFUND_ROWS_GONE,
    REFUND_ACCOUNT_SIDE,
    REFUND_EXPENSE_SIDE,
    PAYMENT_ROWS_GONE,
    PAYMENT_ACCOUNT_SIDE,
    PAYMENT_EXPENSE_SIDE,
];

pub(crate) async fn authorize_purge(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT set_config('finance.purging_company', $1 || ':' || txid_current()::text, true)",
    )
    .bind(company_id.to_string())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub struct PgCompanyDataRepository {
    pool: PgPool,
}

impl PgCompanyDataRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataRepository for PgCompanyDataRepository {
    async fn count(&self, company_id: Uuid) -> Result<CompanyFinanceCounts, RepositoryError> {
        let row: (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.accounts WHERE company_id = $1),
               (SELECT count(*) FROM finance.transactions WHERE company_id = $1),
               (SELECT count(*) FROM finance.categories WHERE company_id = $1),
               (SELECT count(*) FROM finance.titles WHERE company_id = $1),
               (SELECT count(*) FROM finance.settlements WHERE company_id = $1),
               (SELECT count(*) FROM finance.contracts WHERE company_id = $1),
               (SELECT count(*) FROM finance.fixations WHERE company_id = $1),
               (SELECT count(*) FROM finance.contract_links WHERE company_id = $1),
               (SELECT count(*) FROM finance.purchases WHERE company_id = $1),
               (SELECT count(*) FROM finance.sales WHERE company_id = $1),
               (SELECT count(*) FROM finance.withdrawals WHERE company_id = $1),
               (SELECT count(*) FROM finance.input_purchases WHERE company_id = $1),
               (SELECT count(*) FROM finance.board_prices WHERE company_id = $1),
               (SELECT count(*) FROM finance.freights WHERE company_id = $1),
               (SELECT count(*) FROM finance.settings WHERE company_id = $1),
               (SELECT count(*) FROM finance.company_withdrawals WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let withholdings: (i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.withholding_taxes WHERE company_id = $1),
               (SELECT count(*) FROM finance.producer_withholdings WHERE company_id = $1),
               (SELECT count(*) FROM finance.monthly_withholdings WHERE company_id = $1),
               (SELECT count(*) FROM finance.brokerages WHERE company_id = $1),
               (SELECT count(*) FROM finance.commissions WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let quality: (i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.quality_standard_items WHERE company_id = $1),
               (SELECT count(*) FROM finance.contract_quality_items WHERE company_id = $1),
               (SELECT count(*) FROM finance.employee_payments WHERE company_id = $1),
               (SELECT count(*) FROM finance.offsets WHERE company_id = $1),
               (SELECT count(*) FROM finance.barter_purchases WHERE company_id = $1),
               (SELECT count(*) FROM finance.contract_attachments WHERE company_id = $1),
               (SELECT count(*) FROM finance.contract_buyers WHERE company_id = $1),
               (SELECT count(*) FROM finance.partner_contracts WHERE company_id = $1),
               (SELECT count(*) FROM finance.partner_contract_attachments WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let service: (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.service_contracts WHERE company_id = $1),
               (SELECT count(*) FROM finance.service_lines WHERE company_id = $1),
               (SELECT count(*) FROM finance.service_ticket_links WHERE company_id = $1),
               (SELECT count(*) FROM finance.service_statements WHERE company_id = $1),
               (SELECT count(*) FROM finance.service_statement_items WHERE company_id = $1),
               (SELECT count(*) FROM finance.service_contract_attachments WHERE company_id = $1),
               (SELECT count(*) FROM finance.withdrawal_waiver_allocations WHERE company_id = $1),
               (SELECT count(*) FROM finance.waiver_shortfall_charges WHERE company_id = $1),
               (SELECT count(*) FROM finance.waiver_shortfall_charge_reductions
                WHERE company_id = $1),
               (SELECT count(*) FROM finance.sale_allocations WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let documents: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.documents WHERE company_id = $1),
               (SELECT count(*) FROM finance.document_versions WHERE company_id = $1),
               (SELECT count(*) FROM finance.document_links WHERE company_id = $1),
               (SELECT (SELECT count(*) FROM finance.document_invoices WHERE company_id = $1)
                     + (SELECT count(*) FROM finance.document_boletos WHERE company_id = $1)
                     + (SELECT count(*) FROM finance.document_payment_proofs WHERE company_id = $1)
                     + (SELECT count(*) FROM finance.document_receipts WHERE company_id = $1)),
               (SELECT count(*) FROM finance.document_idempotency WHERE company_id = $1),
               (SELECT count(*) FROM finance.fiscal_notes WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let shareholder: (i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.shareholder_reference_prices WHERE company_id = $1),
               (SELECT count(*) FROM finance.shareholder_bill_marks WHERE company_id = $1),
               (SELECT count(*) FROM finance.shareholder_farms
                WHERE company_id = $1 OR farm_company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let shared: (i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.sharing_links
                WHERE low_company_id = $1 OR high_company_id = $1),
               (SELECT count(*) FROM finance.account_offers o
                JOIN finance.sharing_links l ON l.id = o.link_id
                WHERE l.low_company_id = $1 OR l.high_company_id = $1),
               (SELECT count(*) FROM finance.intercompany_payments
                WHERE expense_company_id = $1 OR account_company_id = $1),
               (SELECT count(*) FROM finance.intercompany_refunds
                WHERE expense_company_id = $1 OR account_company_id = $1),
               (SELECT count(*) FROM finance.intercompany_settlements
                WHERE initiator_company_id = $1 OR counterpart_company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let cards: (i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.cards WHERE company_id = $1),
               (SELECT count(*) FROM finance.transaction_cards WHERE company_id = $1),
               (SELECT count(*) FROM finance.credit_cards WHERE company_id = $1),
               (SELECT count(*) FROM finance.card_bills WHERE company_id = $1),
               (SELECT count(*) FROM finance.card_entries WHERE company_id = $1),
               (SELECT count(*) FROM finance.card_bill_payments WHERE company_id = $1),
               (SELECT count(*) FROM finance.expense_refunds WHERE company_id = $1),
               (SELECT count(*) FROM finance.card_labels WHERE company_id = $1),
               (SELECT count(*) FROM finance.title_reimbursements WHERE company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let repeating_salary_lines: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.repeating_salary_lines WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        let write_idempotency: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.write_idempotency WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyFinanceCounts {
            repeating_salary_lines,
            cards: cards.0,
            transaction_cards: cards.1,
            credit_cards: cards.2,
            card_bills: cards.3,
            card_entries: cards.4,
            card_bill_payments: cards.5,
            expense_refunds: cards.6,
            card_labels: cards.7,
            title_reimbursements: cards.8,
            write_idempotency,
            shareholder_reference_prices: shareholder.0,
            shareholder_bill_marks: shareholder.1,
            shareholder_farms: shareholder.2,
            service_contracts: service.0,
            service_lines: service.1,
            service_ticket_links: service.2,
            service_statements: service.3,
            service_statement_items: service.4,
            service_contract_attachments: service.5,
            withdrawal_waiver_allocations: service.6,
            sale_allocations: service.9,
            waiver_shortfall_charges: service.7,
            waiver_shortfall_charge_reductions: service.8,
            sharing_links: shared.0,
            account_offers: shared.1,
            intercompany_payments: shared.2,
            intercompany_refunds: shared.3,
            intercompany_settlements: shared.4,
            withholding_taxes: withholdings.0,
            producer_withholdings: withholdings.1,
            monthly_withholdings: withholdings.2,
            brokerages: withholdings.3,
            commissions: withholdings.4,
            quality_standard_items: quality.0,
            contract_quality_items: quality.1,
            employee_payments: quality.2,
            offsets: quality.3,
            barter_purchases: quality.4,
            contract_attachments: quality.5,
            documents: documents.0,
            document_versions: documents.1,
            document_links: documents.2,
            document_satellites: documents.3,
            document_idempotency: documents.4,
            fiscal_notes: documents.5,
            contract_buyers: quality.6,
            partner_contracts: quality.7,
            partner_contract_attachments: quality.8,
            accounts: row.0,
            transactions: row.1,
            categories: row.2,
            titles: row.3,
            settlements: row.4,
            contracts: row.5,
            fixations: row.6,
            contract_links: row.7,
            purchases: row.8,
            sales: row.9,
            withdrawals: row.10,
            input_purchases: row.11,
            board_prices: row.12,
            freights: row.13,
            settings: row.14,
            company_withdrawals: row.15,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox_entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, inbox_entry).await? {
            return Ok(false);
        }
        authorize_purge(&mut tx, company_id).await?;
        for statement in PURGE_ORDER {
            sqlx::query(statement)
                .bind(company_id)
                .execute(&mut *tx)
                .await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
