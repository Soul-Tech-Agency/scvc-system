use std::sync::Arc;

use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::finance_directory::FinanceDirectory;
use super::stock_directory::StockDirectory;

pub struct PartnerPurgeGuard {
    stock: Arc<dyn StockDirectory>,
    finance: Arc<dyn FinanceDirectory>,
}

impl PartnerPurgeGuard {
    pub fn new(stock: Arc<dyn StockDirectory>, finance: Arc<dyn FinanceDirectory>) -> Self {
        Self { stock, finance }
    }

    pub async fn check(&self, company_id: Uuid, partner_id: Uuid) -> Result<(), UseCaseError> {
        let balance = self
            .stock
            .has_partner_balance(company_id, partner_id)
            .await?;
        let open = self
            .finance
            .partner_open_items(company_id, partner_id)
            .await?;
        let blocks: Vec<&str> = [
            (balance, "saldo de grãos"),
            (open.title, "conta em aberto"),
            (open.contract, "contrato em aberto"),
        ]
        .into_iter()
        .filter_map(|(holds, name)| holds.then_some(name))
        .collect();
        let listed = match blocks.split_last() {
            None => return Ok(()),
            Some((only, [])) => (*only).to_string(),
            Some((last, others)) => format!("{} e {last}", others.join(", ")),
        };
        Err(DomainError::Rule {
            code: "partner_has_open_items",
            message: format!(
                "Não é possível excluir este parceiro de vez: ele ainda tem {listed}. Resolva antes de excluir."
            ),
        }
        .into())
    }
}
