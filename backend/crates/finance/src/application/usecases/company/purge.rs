use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_data_repository::{
    CompanyDataRepository, CompanyFinanceCounts,
};
use crate::application::repositories::traits::unit_of_work::{Changes, UnitOfWork};
use crate::application::usecases::require_system;
use crate::enterprise::entities::contract_attachment::company_folder;

use std::sync::Arc;

pub struct PurgeCompanyFinanceRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyFinanceResponse {
    pub data: Option<CompanyFinanceCounts>,
}

pub struct PurgeCompanyFinanceUseCase {
    company_data: Arc<dyn CompanyDataRepository>,
    unit_of_work: Arc<dyn UnitOfWork>,
    file_storage: Arc<dyn FileStorage>,
}

impl PurgeCompanyFinanceUseCase {
    pub fn new(
        company_data: Arc<dyn CompanyDataRepository>,
        unit_of_work: Arc<dyn UnitOfWork>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            company_data,
            unit_of_work,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyFinanceRequest,
    ) -> Result<PurgeCompanyFinanceResponse, UseCaseError> {
        require_system(actor)?;

        self.file_storage
            .delete_prefix(&company_folder(actor.company_id()))
            .await?;
        let counts = self.company_data.count(actor.company_id()).await?;
        if counts.is_empty() {
            self.unit_of_work
                .commit(Changes::received(request.inbox))
                .await?;
            return Ok(PurgeCompanyFinanceResponse { data: None });
        }

        let mut after = json!({
            "accounts": counts.accounts,
            "transactions": counts.transactions,
            "categories": counts.categories,
            "titles": counts.titles,
            "settlements": counts.settlements,
            "contracts": counts.contracts,
            "fixations": counts.fixations,
            "contract_links": counts.contract_links,
            "purchases": counts.purchases,
            "sales": counts.sales,
            "withdrawals": counts.withdrawals,
            "input_purchases": counts.input_purchases,
            "board_prices": counts.board_prices,
            "freights": counts.freights,
            "settings": counts.settings,
            "withholding_taxes": counts.withholding_taxes,
            "producer_withholdings": counts.producer_withholdings,
            "monthly_withholdings": counts.monthly_withholdings,
            "brokerages": counts.brokerages,
            "commissions": counts.commissions,
            "quality_standard_items": counts.quality_standard_items,
            "contract_quality_items": counts.contract_quality_items,
            "employee_payments": counts.employee_payments,
            "offsets": counts.offsets,
            "barter_purchases": counts.barter_purchases,
            "contract_attachments": counts.contract_attachments,
            "contract_buyers": counts.contract_buyers,
            "partner_contracts": counts.partner_contracts,
            "partner_contract_attachments": counts.partner_contract_attachments,
            "sharing_links": counts.sharing_links,
            "account_offers": counts.account_offers,
            "intercompany_payments": counts.intercompany_payments,
            "service_contracts": counts.service_contracts,
            "service_lines": counts.service_lines,
            "service_ticket_links": counts.service_ticket_links,
            "service_statements": counts.service_statements,
            "service_statement_items": counts.service_statement_items,
            "service_contract_attachments": counts.service_contract_attachments,
            "withdrawal_waiver_allocations": counts.withdrawal_waiver_allocations,
            "waiver_shortfall_charges": counts.waiver_shortfall_charges,
            "waiver_shortfall_charge_reductions": counts.waiver_shortfall_charge_reductions,
        });
        if let Some(fields) = after.as_object_mut() {
            fields.insert(
                "sale_allocations".to_string(),
                json!(counts.sale_allocations),
            );
            fields.insert(
                "company_withdrawals".to_string(),
                json!(counts.company_withdrawals),
            );
            fields.insert(
                "shareholder_reference_prices".to_string(),
                json!(counts.shareholder_reference_prices),
            );
            fields.insert(
                "shareholder_bill_marks".to_string(),
                json!(counts.shareholder_bill_marks),
            );
            fields.insert(
                "shareholder_farms".to_string(),
                json!(counts.shareholder_farms),
            );
            fields.insert(
                "repeating_salary_lines".to_string(),
                json!(counts.repeating_salary_lines),
            );
            fields.insert("cards".to_string(), json!(counts.cards));
            fields.insert(
                "transaction_cards".to_string(),
                json!(counts.transaction_cards),
            );
            fields.insert("credit_cards".to_string(), json!(counts.credit_cards));
            fields.insert("card_bills".to_string(), json!(counts.card_bills));
            fields.insert("card_entries".to_string(), json!(counts.card_entries));
            fields.insert(
                "card_bill_payments".to_string(),
                json!(counts.card_bill_payments),
            );
            fields.insert("expense_refunds".to_string(), json!(counts.expense_refunds));
            fields.insert(
                "intercompany_refunds".to_string(),
                json!(counts.intercompany_refunds),
            );
            fields.insert(
                "intercompany_settlements".to_string(),
                json!(counts.intercompany_settlements),
            );
            fields.insert("card_labels".to_string(), json!(counts.card_labels));
            fields.insert(
                "title_reimbursements".to_string(),
                json!(counts.title_reimbursements),
            );
            fields.insert(
                "write_idempotency".to_string(),
                json!(counts.write_idempotency),
            );
        }
        let action = ActionPerformed::new(
            actor,
            "finance.company_purged",
            "company",
            actor.company_id(),
        )
        .after(after);
        let purged = self
            .company_data
            .purge(actor.company_id(), &action, &request.inbox)
            .await?;

        Ok(PurgeCompanyFinanceResponse {
            data: purged.then_some(counts),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, inbox};
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn usecase(kit: &Kit) -> PurgeCompanyFinanceUseCase {
        PurgeCompanyFinanceUseCase::new(kit.store.clone(), kit.store.clone(), kit.storage.clone())
    }

    #[tokio::test]
    async fn purges_every_record_of_the_company_and_only_of_it() {
        let kit = Kit::new();
        let other = Kit::new();
        kit.manual_title(TitleKind::Payable, "2026-04-10", 100);
        kit.account("Caixa", 0);
        other.account("Outra", 0);
        other.store.seed(|_| {});

        let counts = usecase(&kit)
            .handle(
                &kit.system(),
                PurgeCompanyFinanceRequest {
                    inbox: inbox("finance.CompanyPurged"),
                },
            )
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(counts.accounts, 1);
        assert_eq!(counts.titles, 1);
        assert_eq!(counts.categories, 13);
        let state = kit.store.state();
        assert!(state.accounts.is_empty() && state.titles.is_empty());
        assert_eq!(state.actions[0].action, "finance.company_purged");
        assert_eq!(other.store.state().accounts.len(), 1);
    }

    #[tokio::test]
    async fn a_company_without_data_records_only_the_event() {
        let kit = Kit::new();

        let response = usecase(&kit)
            .handle(
                &kit.system(),
                PurgeCompanyFinanceRequest {
                    inbox: inbox("finance.CompanyPurged"),
                },
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(kit.store.actions().is_empty());
        assert_eq!(kit.store.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let kit = Kit::new();

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    PurgeCompanyFinanceRequest {
                        inbox: inbox("finance.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
