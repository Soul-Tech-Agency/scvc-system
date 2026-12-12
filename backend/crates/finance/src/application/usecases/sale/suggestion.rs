use std::collections::HashSet;

use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::services::fill_in_order::{FillCandidate, fill_in_order};
use crate::enterprise::value_objects::allocation::{Allocation, AllocationLine};
use crate::enterprise::value_objects::contract_kind::ContractKind;

const PAGE_SIZE: u32 = 100;

pub struct SuggestAllocationsRequest {
    pub id: Uuid,
}

pub struct SuggestionCandidate {
    pub contract: Contract,
    pub delivered: i64,
    pub remaining: i64,
    pub complete: bool,
    pub over_delivered: bool,
    pub has_brokerage: bool,
}

pub struct SuggestAllocationsResponse {
    pub candidates: Vec<SuggestionCandidate>,
    pub lines: Vec<AllocationLine>,
    pub labels: Labels,
}

pub struct SuggestAllocationsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl SuggestAllocationsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SuggestAllocationsRequest,
    ) -> Result<SuggestAllocationsResponse, UseCaseError> {
        actor.require("sale:read")?;

        let sale = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        let contracts = self.contracts_of(actor.company_id(), &sale).await?;
        let ids: Vec<Uuid> = contracts.iter().map(Contract::id).collect();
        let (totals, brokered) = if ids.is_empty() {
            (Default::default(), HashSet::new())
        } else {
            let totals = self
                .repositories
                .contracts
                .totals(actor.company_id(), &ids)
                .await?;
            let brokered: HashSet<Uuid> = self
                .repositories
                .brokerages
                .current_of(actor.company_id(), &ids)
                .await?
                .iter()
                .map(Brokerage::contract_id)
                .collect();
            (totals, brokered)
        };
        let counted = !sale.is_undone();
        let candidates: Vec<SuggestionCandidate> = contracts
            .into_iter()
            .map(|contract| {
                let delivered = totals
                    .get(&contract.id())
                    .map_or(0, |totals| totals.delivered);
                let own = sale
                    .allocation_of(contract.id())
                    .filter(|_| counted)
                    .map_or(0, Allocation::quantity);
                let delivered = delivered - own;
                SuggestionCandidate {
                    remaining: (contract.quantity() - delivered).max(0),
                    complete: delivered >= contract.quantity(),
                    over_delivered: delivered > contract.quantity(),
                    has_brokerage: brokered.contains(&contract.id()),
                    delivered,
                    contract,
                }
            })
            .collect();
        let fill = fill_in_order(
            &candidates
                .iter()
                .map(|candidate| FillCandidate {
                    contract_id: candidate.contract.id(),
                    remaining: candidate.remaining,
                    complete: candidate.complete,
                })
                .collect::<Vec<_>>(),
            sale.quantity(),
        );
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                partners: candidates
                    .iter()
                    .map(|candidate| candidate.contract.partner_id())
                    .collect(),
                ..LabelIds::default()
            },
        )
        .await?;
        Ok(SuggestAllocationsResponse {
            candidates,
            lines: fill.lines,
            labels,
        })
    }

    async fn contracts_of(
        &self,
        company_id: Uuid,
        sale: &Sale,
    ) -> Result<Vec<Contract>, UseCaseError> {
        let (Some(buyer_id), Some(harvest_id)) = (sale.buyer_id(), sale.harvest_id()) else {
            return Ok(Vec::new());
        };
        if sale.movement_kind() == MovementKind::Transfer {
            return Ok(Vec::new());
        }
        let filter = ContractFilter {
            kind: Some(ContractKind::Sale),
            product_id: Some(sale.product_id()),
            harvest_id: Some(harvest_id),
            open: Some(true),
            ..ContractFilter::default()
        };
        let mut contracts = Vec::new();
        let mut page = 1;
        loop {
            let found = self
                .repositories
                .contracts
                .list(
                    company_id,
                    &filter,
                    &PageRequest::new(Some(page), Some(PAGE_SIZE))?,
                )
                .await?;
            let read = found.items.len();
            contracts.extend(found.items);
            if read < PAGE_SIZE as usize || contracts.len() as i64 >= found.total {
                break;
            }
            page += 1;
        }
        contracts.retain(|contract| contract.deleted_at().is_none() && contract.is_buyer(buyer_id));
        contracts.sort_by_key(|contract| {
            (
                contract.delivery_from(),
                contract.created_at(),
                contract.id(),
            )
        });
        Ok(contracts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn sale_contract(kit: &Kit, sacks_count: i64) -> Contract {
        kit.contract(
            ContractKind::Sale,
            sacks_count,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    }

    async fn suggest(kit: &Kit, sale: &Sale) -> SuggestAllocationsResponse {
        SuggestAllocationsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["sale:read"]),
                SuggestAllocationsRequest { id: sale.id() },
            )
            .await
            .unwrap()
    }

    fn deliver(kit: &Kit, contract: &Contract, sacks_count: i64) {
        let mut delivered = kit.sale(kit.buyer, sacks_count, "2026-03-01T15:00:00Z");
        delivered
            .price_by_fixed_contract(contract.id(), 12_000, None)
            .unwrap();
        kit.store_sale(&delivered);
    }

    #[tokio::test]
    async fn fills_the_buyers_contracts_oldest_first_each_up_to_what_it_lacks() {
        let kit = Kit::new();
        let a = sale_contract(&kit, 1_000);
        let b = sale_contract(&kit, 1_000);
        deliver(&kit, &a, 900);
        let sale = kit.sale(kit.buyer, 400, "2026-03-05T15:00:00Z");

        let response = suggest(&kit, &sale).await;

        assert_eq!(
            response.lines,
            vec![
                AllocationLine {
                    target_id: a.id(),
                    quantity: sacks(100),
                },
                AllocationLine {
                    target_id: b.id(),
                    quantity: sacks(300),
                },
            ]
        );
        let first = &response.candidates[0];
        assert_eq!(first.contract.id(), a.id());
        assert_eq!(first.delivered, sacks(900));
        assert_eq!(first.remaining, sacks(100));
        assert!(!first.complete);
    }

    #[tokio::test]
    async fn a_complete_contract_is_listed_but_never_filled() {
        let kit = Kit::new();
        let a = sale_contract(&kit, 100);
        let b = sale_contract(&kit, 1_000);
        deliver(&kit, &a, 120);
        let sale = kit.sale(kit.buyer, 50, "2026-03-05T15:00:00Z");

        let response = suggest(&kit, &sale).await;

        assert_eq!(response.candidates.len(), 2);
        assert!(response.candidates[0].complete);
        assert!(response.candidates[0].over_delivered);
        assert_eq!(response.candidates[0].remaining, 0);
        assert_eq!(response.lines.len(), 1);
        assert_eq!(response.lines[0].target_id, b.id());
    }

    #[tokio::test]
    async fn the_sales_own_shares_are_left_out_so_reopening_suggests_what_was_saved() {
        let kit = Kit::new();
        let a = sale_contract(&kit, 100);
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-05T15:00:00Z");
        sale.price_by_fixed_contract(a.id(), 12_000, None).unwrap();
        kit.store_sale(&sale);

        let response = suggest(&kit, &sale).await;

        assert!(!response.candidates[0].complete);
        assert_eq!(response.candidates[0].delivered, 0);
        assert_eq!(response.lines[0].quantity, sacks(100));
    }

    #[tokio::test]
    async fn leaves_out_closed_contracts_and_other_buyers_and_a_sale_without_buyer_gets_none() {
        let kit = Kit::new();
        let mut closed = sale_contract(&kit, 100);
        closed.close();
        kit.store.seed(|state| {
            state.contracts.retain(|stored| stored.id() != closed.id());
            state.contracts.push(closed.clone());
        });
        let open = sale_contract(&kit, 100);
        let other_buyer = kit.sale(kit.producer, 10, "2026-03-05T15:00:00Z");
        let no_buyer = kit.sale_without_buyer(10, "2026-03-05T15:00:00Z");
        let sale = kit.sale(kit.buyer, 10, "2026-03-05T15:00:00Z");

        let ids: Vec<Uuid> = suggest(&kit, &sale)
            .await
            .candidates
            .iter()
            .map(|candidate| candidate.contract.id())
            .collect();

        assert_eq!(ids, [open.id()]);
        assert!(suggest(&kit, &other_buyer).await.candidates.is_empty());
        assert!(suggest(&kit, &no_buyer).await.candidates.is_empty());
    }

    #[tokio::test]
    async fn needs_sale_read_and_finds_only_the_companys_sale() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 10, "2026-03-05T15:00:00Z");
        let usecase = SuggestAllocationsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let forbidden = usecase
            .handle(
                &kit.member(&["sale:update"]),
                SuggestAllocationsRequest { id: sale.id() },
            )
            .await;
        let elsewhere = usecase
            .handle(
                &crate::application::usecases::fixtures::owner(Uuid::now_v7()),
                SuggestAllocationsRequest { id: sale.id() },
            )
            .await;

        assert!(matches!(
            forbidden,
            Err(UseCaseError::Forbidden("sale:read"))
        ));
        assert!(matches!(elsewhere, Err(UseCaseError::NotFound("sale"))));
    }
}
