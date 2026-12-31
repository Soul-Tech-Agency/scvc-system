use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::sale_directory::{MovedSales, SaleContract, SaleDirectory};

/// Its value is all the gross result this fake knows.
#[derive(Clone, Copy)]
pub struct FakeSale {
    pub harvest_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub value: i64,
}

#[derive(Default)]
pub struct FakeSaleDirectory {
    titles: HashMap<(Uuid, Uuid), Uuid>,
    contracts: HashMap<(Uuid, Uuid), Vec<SaleContract>>,
    sales: HashMap<(Uuid, Uuid), FakeSale>,
}

impl FakeSaleDirectory {
    pub fn with(mut self, company_id: Uuid, movement_id: Uuid, title_id: Uuid) -> Self {
        self.titles.insert((company_id, movement_id), title_id);
        self
    }

    pub fn in_contract(
        mut self,
        company_id: Uuid,
        movement_id: Uuid,
        number: &str,
        harvest_id: Uuid,
    ) -> Self {
        self.contracts
            .entry((company_id, movement_id))
            .or_default()
            .push(SaleContract {
                number: Some(number.to_string()),
                harvest_id,
            });
        self
    }

    pub fn sold(mut self, company_id: Uuid, movement_id: Uuid, sale: FakeSale) -> Self {
        self.sales.insert((company_id, movement_id), sale);
        self
    }
}

#[async_trait]
impl SaleDirectory for FakeSaleDirectory {
    async fn titles_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError> {
        Ok(movement_ids
            .iter()
            .filter_map(|id| {
                self.titles
                    .get(&(company_id, *id))
                    .map(|title| (*id, *title))
            })
            .collect())
    }

    async fn contracts_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SaleContract>>, UseCaseError> {
        Ok(movement_ids
            .iter()
            .filter_map(|id| Some((*id, self.contracts.get(&(company_id, *id))?.clone())))
            .collect())
    }

    async fn sales_moved(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
        moved: &[(Uuid, Option<Uuid>)],
    ) -> Result<HashMap<(Uuid, Uuid), MovedSales>, UseCaseError> {
        let moved: HashMap<_, _> = moved.iter().copied().collect();
        let mut found: HashMap<(Uuid, Uuid), MovedSales> = HashMap::new();
        for ((_, movement_id), sale) in self.sales.iter().filter(|((id, _), _)| *id == company_id) {
            let before = Some(sale.harvest_id);
            let after = moved.get(movement_id).copied().unwrap_or(before);
            for harvest_id in harvest_ids {
                if ![before, after].contains(&Some(*harvest_id)) {
                    continue;
                }
                let sales = found.entry((*harvest_id, sale.product_id)).or_default();
                if before == Some(*harvest_id) {
                    sales.sold_before += sale.quantity;
                    *sales.gross_result_before.get_or_insert(0) += sale.value;
                }
                if after == Some(*harvest_id) {
                    sales.sold_after += sale.quantity;
                    *sales.gross_result_after.get_or_insert(0) += sale.value;
                }
            }
        }
        Ok(found)
    }
}
