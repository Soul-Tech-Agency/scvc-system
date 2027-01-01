use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataRepository, CompanyFinanceCounts,
};

macro_rules! count {
    ($items:expr, $company_id:expr) => {
        $items
            .iter()
            .filter(|item| item.company_id() == $company_id)
            .count() as i64
    };
}

#[async_trait]
impl CompanyDataRepository for FakeFinance {
    async fn count(&self, company_id: Uuid) -> Result<CompanyFinanceCounts, RepositoryError> {
        let state = self.state();
        Ok(CompanyFinanceCounts {
            accounts: count!(state.accounts, company_id),
            transactions: count!(state.transactions, company_id),
            categories: count!(state.categories, company_id),
            titles: count!(state.titles, company_id),
            settlements: count!(state.settlements, company_id),
            contracts: count!(state.contracts, company_id),
            fixations: count!(state.fixations, company_id),
            contract_links: count!(state.links, company_id),
            purchases: count!(state.purchases, company_id),
            sales: count!(state.sales, company_id),
            withdrawals: count!(state.withdrawals, company_id),
            company_withdrawals: state
                .company_withdrawals
                .iter()
                .filter(|row| row.company_id == company_id)
                .count() as i64,
            input_purchases: count!(state.input_purchases, company_id),
            board_prices: count!(state.board_prices, company_id),
            freights: count!(state.freights, company_id),
            settings: count!(state.settings, company_id),
            withholding_taxes: count!(state.withholding_taxes, company_id),
            producer_withholdings: count!(state.producer_withholdings, company_id),
            monthly_withholdings: count!(state.monthly_withholdings, company_id),
            brokerages: count!(state.brokerages, company_id),
            commissions: count!(state.commissions, company_id),
            quality_standard_items: state
                .quality_standards
                .iter()
                .filter(|standard| standard.company_id() == company_id)
                .map(|standard| standard.items().len() as i64)
                .sum(),
            contract_quality_items: state
                .contract_qualities
                .iter()
                .filter(|quality| quality.company_id() == company_id)
                .map(|quality| quality.items().len() as i64)
                .sum(),
            employee_payments: count!(state.employee_payments, company_id),
            offsets: count!(state.offsets, company_id),
            barter_purchases: state
                .contracts
                .iter()
                .filter(|contract| contract.company_id() == company_id)
                .map(|contract| contract.barter_purchase_ids().len() as i64)
                .sum(),
            contract_attachments: count!(state.contract_attachments, company_id),
            contract_buyers: state
                .contracts
                .iter()
                .filter(|contract| contract.company_id() == company_id)
                .map(|contract| contract.additional_buyer_ids().len() as i64)
                .sum(),
            partner_contracts: count!(state.partner_contracts, company_id),
            partner_contract_attachments: count!(state.partner_contract_attachments, company_id),
            service_contracts: count!(state.service_contracts, company_id),
            service_lines: state
                .service_contracts
                .iter()
                .filter(|contract| contract.company_id() == company_id)
                .map(|contract| contract.lines().len() as i64)
                .sum(),
            service_ticket_links: count!(state.service_links, company_id),
            service_statements: count!(state.service_statements, company_id),
            service_statement_items: state
                .service_statements
                .iter()
                .filter(|statement| statement.company_id() == company_id)
                .map(|statement| statement.items().len() as i64)
                .sum(),
            service_contract_attachments: count!(state.service_contract_attachments, company_id),
            withdrawal_waiver_allocations: state
                .withdrawals
                .iter()
                .filter(|withdrawal| withdrawal.company_id() == company_id)
                .map(|withdrawal| {
                    (withdrawal.waiver().active().len() + withdrawal.waiver().ended().len()) as i64
                })
                .sum(),
            sale_allocations: state
                .sales
                .iter()
                .filter(|sale| sale.company_id() == company_id)
                .map(|sale| {
                    (sale.allocations().active().len() + sale.allocations().ended().len()) as i64
                })
                .sum(),
            waiver_shortfall_charges: count!(state.shortfall_charges, company_id),
            waiver_shortfall_charge_reductions: state
                .shortfall_reductions
                .iter()
                .filter(|reduction| reduction.company_id == company_id)
                .count() as i64,
            shareholder_reference_prices: count!(state.shareholder_prices, company_id),
            shareholder_bill_marks: count!(state.shareholder_marks, company_id),
            shareholder_farms: state
                .shareholder_farms
                .iter()
                .filter(|(company, choice)| {
                    *company == company_id || choice.farm_company_id == company_id
                })
                .count() as i64,
            repeating_salary_lines: count!(state.repeating_salary_lines, company_id),
            cards: count!(state.cards, company_id),
            transaction_cards: state
                .card_marks
                .iter()
                .filter(|mark| mark.company_id == company_id)
                .count() as i64,
            ..CompanyFinanceCounts::default()
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let key = (inbox.event_id, inbox.subscriber.to_string());
        if state.inbox.contains(&key) {
            return Ok(false);
        }
        state
            .accounts
            .retain(|item| item.company_id() != company_id);
        state
            .transactions
            .retain(|item| item.company_id() != company_id);
        state
            .categories
            .retain(|item| item.company_id() != company_id);
        state
            .shareholder_marks
            .retain(|item| item.company_id() != company_id);
        state
            .shareholder_prices
            .retain(|item| item.company_id() != company_id);
        state.shareholder_farms.retain(|(company, choice)| {
            *company != company_id && choice.farm_company_id != company_id
        });
        state.titles.retain(|item| item.company_id() != company_id);
        state
            .contract_advance_moves
            .retain(|entry| entry.company_id != company_id);
        state
            .contract_advances
            .retain(|advance| advance.company_id != company_id);
        state
            .partner_credit_moves
            .retain(|entry| entry.company_id != company_id);
        state
            .partner_credits
            .retain(|credit| credit.company_id != company_id);
        state
            .settlements
            .retain(|item| item.company_id() != company_id);
        state.offsets.retain(|item| item.company_id() != company_id);
        state
            .contract_attachments
            .retain(|item| item.company_id() != company_id);
        state
            .contracts
            .retain(|item| item.company_id() != company_id);
        state
            .fixations
            .retain(|item| item.company_id() != company_id);
        state.links.retain(|item| item.company_id() != company_id);
        state
            .purchases
            .retain(|item| item.company_id() != company_id);
        state.sales.retain(|item| item.company_id() != company_id);
        state
            .withdrawals
            .retain(|item| item.company_id() != company_id);
        state
            .company_withdrawals
            .retain(|row| row.company_id != company_id);
        state
            .service_links
            .retain(|item| item.company_id() != company_id);
        state
            .shortfall_charges
            .retain(|item| item.company_id() != company_id);
        state
            .shortfall_reductions
            .retain(|item| item.company_id != company_id);
        state
            .service_statements
            .retain(|item| item.company_id() != company_id);
        state
            .service_contract_attachments
            .retain(|item| item.company_id() != company_id);
        state
            .service_contracts
            .retain(|item| item.company_id() != company_id);
        state
            .partner_contract_attachments
            .retain(|item| item.company_id() != company_id);
        state
            .partner_contracts
            .retain(|item| item.company_id() != company_id);
        state
            .input_purchases
            .retain(|item| item.company_id() != company_id);
        state
            .employee_payments
            .retain(|item| item.company_id() != company_id);
        state
            .board_prices
            .retain(|item| item.company_id() != company_id);
        state
            .freights
            .retain(|item| item.company_id() != company_id);
        state
            .settings
            .retain(|item| item.company_id() != company_id);
        state
            .withholding_taxes
            .retain(|item| item.company_id() != company_id);
        state
            .withholding_notices
            .retain(|notice| notice.company_id != company_id);
        state
            .producer_withholdings
            .retain(|item| item.company_id() != company_id);
        state
            .monthly_withholdings
            .retain(|item| item.company_id() != company_id);
        state
            .brokerages
            .retain(|item| item.company_id() != company_id);
        state
            .broker_debit_events
            .retain(|item| item.company_id != company_id);
        state
            .broker_debit_proposals
            .retain(|item| item.company_id() != company_id);
        state
            .commission_reversals
            .retain(|item| item.company_id() != company_id);
        state
            .commissions
            .retain(|item| item.company_id() != company_id);
        state
            .quality_standards
            .retain(|item| item.company_id() != company_id);
        state
            .contract_qualities
            .retain(|item| item.company_id() != company_id);
        state.actions.push(action.clone());
        state.inbox.insert(key);
        Ok(true)
    }
}
