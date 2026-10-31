use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, average, paginate};
use crate::application::repositories::traits::contract_repository::{
    ContractFilter, ContractRepository, ContractTotals,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;

#[async_trait]
impl ContractRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Contract>, RepositoryError> {
        Ok(self
            .state()
            .contracts
            .iter()
            .find(|contract| {
                contract.company_id() == company_id && contract.id() == id && !contract.is_removed()
            })
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Contract>, RepositoryError> {
        Ok(self
            .state()
            .contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && ids.contains(&contract.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
        page: &PageRequest,
    ) -> Result<Page<Contract>, RepositoryError> {
        let state = self.state();
        let mut contracts: Vec<Contract> = state
            .contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && !contract.is_removed())
            .filter(|contract| {
                filter.kind.is_none_or(|kind| contract.kind() == kind)
                    && filter
                        .partner_id
                        .is_none_or(|id| contract.partner_id() == id)
                    && filter
                        .product_id
                        .is_none_or(|id| contract.product_id() == id)
                    && filter
                        .harvest_id
                        .is_none_or(|id| contract.harvest_id() == id)
                    && filter
                        .payment_modality
                        .is_none_or(|modality| contract.payment().modality() == modality)
                    && filter.open.is_none_or(|open| contract.is_open() == open)
                    && filter.number.as_deref().is_none_or(|number| {
                        contract
                            .number()
                            .is_some_and(|stored| stored.same_as(number))
                    })
                    && filter.broker_id.is_none_or(|broker_id| {
                        state.brokerages.iter().any(|brokerage| {
                            brokerage.contract_id() == contract.id()
                                && brokerage.is_current()
                                && brokerage.broker_id() == broker_id
                        })
                    })
                    && filter.signed.is_none_or(|signed| {
                        state.contract_attachments.iter().any(|attachment| {
                            attachment.contract_id() == contract.id() && !attachment.is_removed()
                        }) == signed
                    })
            })
            .cloned()
            .collect();
        drop(state);
        contracts.sort_by_key(|contract| std::cmp::Reverse((contract.created_at(), contract.id())));
        Ok(paginate(contracts, page))
    }

    async fn totals(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ContractTotals>, RepositoryError> {
        let state = self.state();
        let mut totals = HashMap::new();
        for contract in state
            .contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && ids.contains(&contract.id()))
        {
            let covered = state
                .links
                .iter()
                .filter(|link| link.touches(contract.id()))
                .map(|link| link.quantity())
                .sum();
            let figures = match contract.kind() {
                ContractKind::Purchase => {
                    let purchases: Vec<_> = state
                        .purchases
                        .iter()
                        .filter(|purchase| {
                            purchase.contract_id() == Some(contract.id())
                                && purchase.status() != CommercialStatus::Canceled
                        })
                        .collect();
                    let delivered = purchases.iter().map(|purchase| purchase.quantity()).sum();
                    let (priced_quantity, average_price) =
                        average(purchases.iter().filter_map(|purchase| {
                            purchase
                                .item()
                                .price_per_sack()
                                .map(|price| (purchase.item().quantity(), price))
                        }));
                    ContractTotals {
                        delivered,
                        priced_quantity,
                        average_price,
                        fixed: delivered,
                        fixation_average_price: None,
                        unpriced_delivered: 0,
                        covered,
                    }
                }
                ContractKind::Sale => {
                    let sales: Vec<_> = state
                        .sales
                        .iter()
                        .filter(|sale| {
                            sale.contract_id() == Some(contract.id())
                                && sale.status() != CommercialStatus::Canceled
                        })
                        .collect();
                    let delivered = sales.iter().map(|sale| sale.quantity()).sum();
                    let (priced_quantity, average_price) = average(
                        sales
                            .iter()
                            .flat_map(|sale| sale.items())
                            .filter_map(|item| {
                                item.price_per_sack().map(|price| (item.quantity(), price))
                            }),
                    );
                    let (fixed, fixation_average_price) = average(
                        state
                            .fixations
                            .iter()
                            .filter(|fixation| fixation.contract_id() == contract.id())
                            .map(|fixation| (fixation.quantity(), fixation.price_per_sack())),
                    );
                    ContractTotals {
                        delivered,
                        priced_quantity,
                        average_price,
                        fixed,
                        fixation_average_price,
                        unpriced_delivered: sales.iter().map(|sale| sale.unpriced_quantity()).sum(),
                        covered,
                    }
                }
            };
            totals.insert(contract.id(), figures);
        }
        Ok(totals)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state.purchases.iter().any(|purchase| {
            purchase.company_id() == company_id
                && purchase.contract_id() == Some(id)
                && purchase.status() != CommercialStatus::Canceled
        }) || state.sales.iter().any(|sale| {
            sale.company_id() == company_id
                && sale.contract_id() == Some(id)
                && sale.status() != CommercialStatus::Canceled
        }) || state
            .fixations
            .iter()
            .any(|fixation| fixation.company_id() == company_id && fixation.contract_id() == id))
    }

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        Ok(highest_sequence(
            &self.state().contracts,
            company_id,
            kind,
            year,
        ))
    }

    async fn number_taken(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().contracts.iter().any(|contract| {
            contract.company_id() == company_id
                && contract.kind() == kind
                && !contract.is_removed()
                && Some(contract.id()) != except
                && contract
                    .number()
                    .is_some_and(|stored| stored.same_as(number.as_str()))
        }))
    }
}

pub fn highest_sequence(
    contracts: &[Contract],
    company_id: Uuid,
    kind: ContractKind,
    year: i32,
) -> Option<i64> {
    contracts
        .iter()
        .filter(|contract| contract.company_id() == company_id && contract.kind() == kind)
        .filter_map(|contract| contract.number()?.sequence_in(year))
        .max()
}
