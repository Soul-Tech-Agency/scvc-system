use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::sale_repository::{SaleFilter, SaleRepository};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::pricing::Pricing;

fn awaits_contract(sale: &Sale, contracts: &[Contract]) -> bool {
    sale.status() == CommercialStatus::Pending
        && sale.movement_kind() == MovementKind::Exit
        && sale.unallocated_quantity() == sale.quantity()
        && contracts.iter().any(|contract| {
            contract.company_id() == sale.company_id()
                && contract.kind() == ContractKind::Sale
                && contract.is_open()
                && contract.product_id() == sale.product_id()
                && sale.harvest_id() == Some(contract.harvest_id())
                && sale.buyer_id().is_some_and(|id| contract.is_buyer(id))
        })
}

#[async_trait]
impl SaleRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sale>, RepositoryError> {
        Ok(self
            .state()
            .sales
            .iter()
            .find(|sale| sale.company_id() == company_id && sale.id() == id)
            .cloned())
    }

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError> {
        Ok(self
            .state()
            .sales
            .iter()
            .find(|sale| sale.company_id() == company_id && sale.movement_id() == movement_id)
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SaleFilter,
        page: &PageRequest,
    ) -> Result<Page<Sale>, RepositoryError> {
        let state = self.state();
        let mut sales: Vec<Sale> = state
            .sales
            .iter()
            .filter(|sale| sale.company_id() == company_id)
            .filter(|sale| {
                filter.buyer_id.is_none_or(|id| sale.buyer_id() == Some(id))
                    && filter.product_id.is_none_or(|id| sale.product_id() == id)
                    && filter
                        .harvest_id
                        .is_none_or(|id| sale.harvest_id() == Some(id))
                    && filter.status.is_none_or(|status| sale.status() == status)
                    && filter.period.contains(sale.sold_on())
                    && filter.contract_id.is_none_or(|id| sale.is_allocated_to(id))
                    && filter
                        .ticket_id
                        .is_none_or(|id| sale.ticket_id() == Some(id))
                    && filter.movement_id.is_none_or(|id| sale.movement_id() == id)
                    && filter
                        .movement_kind
                        .is_none_or(|kind| sale.movement_kind() == kind)
                    && filter.unallocated.is_none_or(|unallocated| {
                        unallocated
                            == (sale.status() != CommercialStatus::Canceled
                                && sale.movement_kind() == MovementKind::Exit
                                && sale.unallocated_quantity() > 0)
                    })
                    && filter
                        .awaiting_contract
                        .is_none_or(|awaiting| awaiting == awaits_contract(sale, &state.contracts))
            })
            .cloned()
            .collect();
        sales.sort_by_key(|sale| std::cmp::Reverse((sale.sold_on(), sale.created_at(), sale.id())));
        Ok(paginate(sales, page))
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut sales: Vec<Sale> = self
            .state()
            .sales
            .iter()
            .filter(|sale| sale.company_id() == company_id && sale.is_allocated_to(contract_id))
            .cloned()
            .collect();
        sales.sort_by_key(|sale| (sale.sold_on(), sale.created_at(), sale.id()));
        Ok(sales)
    }

    async fn awaiting_fixation(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut sales: Vec<Sale> = self
            .state()
            .sales
            .iter()
            .filter(|sale| {
                sale.company_id() == company_id
                    && sale.status() == CommercialStatus::Pending
                    && sale.allocations().active().iter().any(|allocation| {
                        allocation.target_id() == contract_id
                            && sale
                                .allocation_items(allocation.id())
                                .any(|item| !item.is_priced())
                    })
            })
            .cloned()
            .collect();
        sales.sort_by_key(|sale| (sale.sold_on(), sale.created_at(), sale.id()));
        Ok(sales)
    }

    async fn awaiting_board_price(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let mut sales: Vec<Sale> = self
            .state()
            .sales
            .iter()
            .filter(|sale| {
                sale.company_id() == company_id
                    && sale.product_id() == product_id
                    && sale.is_waiting_for_board_price()
                    && sale.occurred_at() >= since
            })
            .cloned()
            .collect();
        sales.sort_by_key(|sale| (sale.occurred_at(), sale.id()));
        Ok(sales)
    }

    async fn awaiting_contract_lousa(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let state = self.state();
        let mut sales: Vec<Sale> = state
            .sales
            .iter()
            .filter(|sale| {
                sale.company_id() == company_id
                    && sale.product_id() == product_id
                    && sale.status() == CommercialStatus::Pending
                    && sale.unpriced_quantity() > 0
                    && state.contracts.iter().any(|contract| {
                        contract.company_id() == company_id
                            && contract.pricing() == Pricing::BoardPrice
                            && sale.is_allocated_to(contract.id())
                    })
            })
            .cloned()
            .collect();
        sales.sort_by_key(|sale| (sale.occurred_at(), sale.id()));
        Ok(sales)
    }

    async fn late_for_contract_lousa(
        &self,
        after: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> Result<Vec<Sale>, RepositoryError> {
        let state = self.state();
        let mut sales: Vec<Sale> = state
            .sales
            .iter()
            .filter(|sale| {
                sale.status() == CommercialStatus::Pending
                    && sale.unpriced_quantity() > 0
                    && after.is_none_or(|after| (sale.occurred_at(), sale.id()) > after)
                    && state.contracts.iter().any(|contract| {
                        contract.company_id() == sale.company_id()
                            && contract.pricing() == Pricing::BoardPrice
                            && sale.is_allocated_to(contract.id())
                    })
                    && state.board_prices.iter().any(|entry| {
                        entry.company_id() == sale.company_id()
                            && entry.product_id() == sale.product_id()
                            && entry.effective_at() <= sale.occurred_at()
                    })
            })
            .cloned()
            .collect();
        sales.sort_by_key(|sale| (sale.occurred_at(), sale.id()));
        sales.truncate(usize::try_from(limit).unwrap_or(0));
        Ok(sales)
    }

    async fn sales_of_allocations(
        &self,
        company_id: Uuid,
        allocation_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, RepositoryError> {
        let state = self.state();
        let mut found: HashMap<Uuid, Uuid> = state.allocation_sales.clone();
        for sale in &state.sales {
            for allocation in sale.allocations().active() {
                found.insert(allocation.id(), sale.id());
            }
        }
        let company_sales: Vec<Uuid> = state
            .sales
            .iter()
            .filter(|sale| sale.company_id() == company_id)
            .map(|sale| sale.id())
            .collect();
        found.retain(|allocation_id, sale_id| {
            allocation_ids.contains(allocation_id) && company_sales.contains(sale_id)
        });
        Ok(found)
    }

    async fn decided_on_ticket(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
        buyer_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state.sales.iter().any(|sale| {
            let shares = sale.allocations().active();
            sale.company_id() == company_id
                && sale.ticket_id() == Some(ticket_id)
                && (sale.buyer_id().is_some_and(|earlier| earlier != buyer_id)
                    || sale.price_per_sack().is_some()
                    || shares
                        .iter()
                        .any(|share| share.quantity() < sale.quantity())
                    || state.allocation_sales.iter().any(|(id, sale_id)| {
                        *sale_id == sale.id() && !shares.iter().any(|share| share.id() == *id)
                    })
                    || state.company_withdrawals.iter().any(|withdrawal| {
                        withdrawal.company_id == company_id
                            && withdrawal.movement_id == sale.movement_id()
                    }))
        }))
    }
}
