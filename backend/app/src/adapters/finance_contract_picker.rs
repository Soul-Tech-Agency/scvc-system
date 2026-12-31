use std::collections::HashMap;

use async_trait::async_trait;
use finance::ContractPrintKind;
use printable_forms::{ContractKind, ContractPick};
use shared_kernel::{Page, PageRequest, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

const PARTNER_MATCHES: u32 = 200;

pub struct FinanceContractPicker {
    pool: PgPool,
}

impl FinanceContractPicker {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn finance_kind(kind: ContractKind) -> ContractPrintKind {
    match kind {
        ContractKind::Purchase => ContractPrintKind::Purchase,
        ContractKind::Sale => ContractPrintKind::Sale,
    }
}

fn ids<T>(items: &[T], id: impl Fn(&T) -> Uuid) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = items.iter().map(id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

#[async_trait]
impl printable_forms::ContractPicker for FinanceContractPicker {
    async fn search(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<ContractPick>, UseCaseError> {
        let term = search.map(str::trim).filter(|term| !term.is_empty());
        let partner_ids = match term {
            Some(term) => {
                party::search_partner_ids(&self.pool, company_id, term, PARTNER_MATCHES).await?
            }
            None => Vec::new(),
        };
        let found = finance::search_contracts_for_print(
            &self.pool,
            company_id,
            finance_kind(kind),
            term,
            &partner_ids,
            page,
        )
        .await?;
        let partners: HashMap<Uuid, String> = party::find_partners(
            &self.pool,
            company_id,
            &ids(&found.items, |pick| pick.partner_id),
        )
        .await?
        .into_iter()
        .map(|partner| (partner.id, partner.name))
        .collect();
        let products: HashMap<Uuid, String> = inventory::find_products(
            &self.pool,
            company_id,
            &ids(&found.items, |pick| pick.product_id),
        )
        .await?
        .into_iter()
        .map(|product| (product.id, product.name))
        .collect();
        let harvests: HashMap<Uuid, String> = inventory::find_harvests(
            &self.pool,
            company_id,
            &ids(&found.items, |pick| pick.harvest_id),
        )
        .await?
        .into_iter()
        .map(|harvest| (harvest.id, harvest.name))
        .collect();
        Ok(Page {
            items: found
                .items
                .into_iter()
                .map(|pick| ContractPick {
                    id: pick.id,
                    number: pick.number,
                    partner_id: Some(pick.partner_id).filter(|id| partners.contains_key(id)),
                    partner_name: partners.get(&pick.partner_id).cloned(),
                    product_name: products.get(&pick.product_id).cloned(),
                    harvest_name: harvests.get(&pick.harvest_id).cloned(),
                    quantity_grams: pick.quantity_grams,
                    agreed_value: pick.agreed_value,
                    closed: pick.closed,
                    created_at: pick.created_at,
                })
                .collect(),
            total: found.total,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_finance_for_the_same_kind() {
        assert_eq!(
            finance_kind(ContractKind::Purchase),
            ContractPrintKind::Purchase
        );
        assert_eq!(finance_kind(ContractKind::Sale), ContractPrintKind::Sale);
    }

    #[test]
    fn asks_for_each_name_once() {
        let a = Uuid::now_v7();
        let b = Uuid::now_v7();

        assert_eq!(ids(&[b, a, b], |id| *id), {
            let mut expected = vec![a, b];
            expected.sort_unstable();
            expected
        });
    }
}
