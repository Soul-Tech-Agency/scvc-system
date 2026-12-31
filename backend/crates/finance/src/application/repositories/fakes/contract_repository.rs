use std::collections::{BTreeMap, HashMap};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, average, paginate};
use crate::application::repositories::traits::contract_repository::{
    AdvanceEntry, AdvanceMoveLine, AggregateFigure, ContractAdvanceLine, ContractFilter,
    ContractGroupTotals, ContractRepository, ContractTotals, LoadWatch, Removal, RemovalNote,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_advance::{AdvanceMoveTarget, ContractAdvance};
use crate::enterprise::entities::sale::{Sale, SaleItem};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::value_left::ValueLeft;

/// `ContractRepository::people`, the partner first.
pub(super) fn people_of(state: &State, contract: &Contract) -> Vec<Uuid> {
    let brokers = state
        .brokerages
        .iter()
        .filter(|brokerage| brokerage.contract_id() == contract.id())
        .map(|brokerage| brokerage.broker_id());
    let former = state
        .former_partners
        .iter()
        .filter(|(contract_id, _)| *contract_id == contract.id())
        .map(|(_, partner_id)| *partner_id);
    let mut people = contract.buyer_ids();
    for partner_id in brokers.chain(former) {
        if !people.contains(&partner_id) {
            people.push(partner_id);
        }
    }
    people
}

fn load_on(state: &State, title_id: Uuid) -> Option<NaiveDate> {
    let title = state.titles.iter().find(|title| title.id() == title_id)?;
    match title.origin() {
        TitleOrigin::Purchase(id) => state
            .purchases
            .iter()
            .find(|purchase| purchase.id() == id)
            .map(|purchase| purchase.purchased_on()),
        TitleOrigin::Sale(id) | TitleOrigin::SaleAllocation(id) => state
            .sales
            .iter()
            .find(|sale| {
                sale.id() == id
                    || sale
                        .allocations()
                        .active()
                        .iter()
                        .any(|part| part.id() == id)
            })
            .map(|sale| sale.sold_on()),
        TitleOrigin::Fixation(id) => state
            .fixations
            .iter()
            .find(|fixation| fixation.id() == id)
            .map(|fixation| fixation.fixed_on()),
        _ => None,
    }
}

fn advance_line(state: &State, advance: &ContractAdvance) -> Option<ContractAdvanceLine> {
    let entry_of = |id: Uuid| state.transactions.iter().find(|entry| entry.id() == id);
    let paid = entry_of(advance.transaction_id)?;
    Some(ContractAdvanceLine {
        paid_on: paid.occurred_on(),
        account_id: paid.account_id(),
        moves: state
            .contract_advance_moves
            .iter()
            .filter(|entry| entry.advance_id == advance.id)
            .map(|entry| {
                let (title_id, account_id) = match entry.target {
                    AdvanceMoveTarget::Deduction { offset_id } => (
                        state
                            .settlements
                            .iter()
                            .find(|settlement| settlement.offset_id() == Some(offset_id))
                            .map(|settlement| settlement.title_id()),
                        None,
                    ),
                    AdvanceMoveTarget::Return { transaction_id } => (
                        None,
                        entry_of(transaction_id).map(|entry| entry.account_id()),
                    ),
                };
                AdvanceMoveLine {
                    entry: entry.clone(),
                    title_id,
                    load_on: title_id.and_then(|id| load_on(state, id)),
                    fixation: state.titles.iter().any(|title| {
                        Some(title.id()) == title_id
                            && matches!(title.origin(), TitleOrigin::Fixation(_))
                    }),
                    account_id,
                }
            })
            .collect(),
        advance: advance.clone(),
    })
}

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
            .filter(|contract| {
                contract.company_id() == company_id && contract.is_removed() == filter.removed
            })
            .filter(|contract| passes(&state, contract, filter))
            .cloned()
            .collect();
        drop(state);
        contracts.sort_by_key(|contract| {
            std::cmp::Reverse((contract.deleted_at(), contract.created_at(), contract.id()))
        });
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
                                && counts(purchase.status())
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
                        delivered_value: delivered_value(&state, contract),
                        priced_quantity,
                        average_price,
                        fixed: delivered,
                        fixation_average_price: None,
                        unpriced_delivered: 0,
                        covered,
                    }
                }
                ContractKind::Sale => {
                    let items: Vec<_> = allocated_items(&state, contract).collect();
                    let delivered = delivered(&state, contract);
                    let (priced_quantity, average_price) =
                        average(items.iter().filter_map(|item| {
                            item.price_per_sack().map(|price| (item.quantity(), price))
                        }));
                    let (fixed, fixation_average_price) = average(
                        state
                            .fixations
                            .iter()
                            .filter(|fixation| fixation.contract_id() == contract.id())
                            .map(|fixation| (fixation.quantity(), fixation.price_per_sack())),
                    );
                    ContractTotals {
                        delivered,
                        delivered_value: delivered_value(&state, contract),
                        priced_quantity,
                        average_price,
                        fixed,
                        fixation_average_price,
                        unpriced_delivered: items
                            .iter()
                            .filter(|item| !item.is_priced())
                            .map(|item| item.quantity())
                            .sum(),
                        covered,
                    }
                }
            };
            totals.insert(contract.id(), figures);
        }
        Ok(totals)
    }

    async fn aggregate(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
    ) -> Result<Vec<ContractGroupTotals>, RepositoryError> {
        let filter = &ContractFilter {
            open: None,
            ..filter.clone()
        };
        let state = self.state();
        let mut sums: BTreeMap<(Uuid, Uuid, bool, bool), [i128; 8]> = BTreeMap::new();
        for contract in state.contracts.iter().filter(|contract| {
            contract.company_id() == company_id
                && !contract.is_removed()
                && passes(&state, contract, filter)
        }) {
            let id = contract.id();
            let quantity = i128::from(contract.quantity().unwrap_or(0));
            let is_sale = contract.kind() == ContractKind::Sale;
            let allocated: Vec<(i128, Option<i128>)> = if is_sale {
                allocated_items(&state, contract)
                    .map(|item| {
                        (
                            i128::from(item.quantity()),
                            item.price_per_sack().map(i128::from),
                        )
                    })
                    .collect()
            } else {
                state
                    .purchases
                    .iter()
                    .filter(|purchase| {
                        purchase.contract_id() == Some(id) && counts(purchase.status())
                    })
                    .map(|purchase| {
                        (
                            i128::from(purchase.item().quantity()),
                            purchase.item().price_per_sack().map(i128::from),
                        )
                    })
                    .collect()
            };
            let delivered = i128::from(delivered(&state, contract));
            let priced_quantity: i128 = allocated
                .iter()
                .filter(|(_, p)| p.is_some())
                .map(|(q, _)| q)
                .sum();
            let priced_amount: i128 = allocated.iter().filter_map(|(q, p)| Some(q * (*p)?)).sum();
            let (fixed_quantity, fixed_amount) = state
                .fixations
                .iter()
                .filter(|fixation| fixation.contract_id() == id)
                .fold((0_i128, 0_i128), |(q, a), fixation| {
                    let quantity = i128::from(fixation.quantity());
                    (
                        q + quantity,
                        a + quantity * i128::from(fixation.price_per_sack()),
                    )
                });
            let remainder = (quantity - delivered).max(0);
            let share = |amount: i128, part: i128, whole: i128| {
                if whole == 0 { 0 } else { amount * part / whole }
            };
            let (contracted_priced, contracted_amount, moving_priced, moving_amount) =
                match contract.pricing() {
                    Pricing::Fixed(price) => {
                        let price = i128::from(price);
                        (quantity, quantity * price, remainder, remainder * price)
                    }
                    Pricing::ToBeFixed | Pricing::BoardPrice if is_sale => {
                        let priced = fixed_quantity.min(quantity);
                        let moving = (fixed_quantity - priced_quantity).max(0).min(remainder);
                        (
                            priced,
                            share(fixed_amount, priced, fixed_quantity),
                            moving,
                            share(fixed_amount, moving, fixed_quantity),
                        )
                    }
                    Pricing::ToBeFixed | Pricing::BoardPrice => {
                        let priced = priced_quantity.min(quantity);
                        (priced, share(priced_amount, priced, priced_quantity), 0, 0)
                    }
                };
            let sum = sums
                .entry((
                    contract.harvest_id(),
                    contract.product_id(),
                    is_sale,
                    contract.is_open(),
                ))
                .or_default();
            sum[0] += quantity;
            sum[1] += quantity - contracted_priced;
            sum[2] += contracted_amount;
            sum[3] += remainder;
            sum[4] += remainder - moving_priced;
            sum[5] += moving_amount;
            let left = contract
                .missing_value(delivered_value(&state, contract))
                .unwrap_or(0);
            sum[6] += i128::from(left > 0);
            sum[7] += i128::from(left);
        }
        let money = |amount: i128| i64::try_from((amount + 30_000) / 60_000).ok();
        Ok(sums
            .into_iter()
            .map(|((harvest_id, product_id, is_sale, open), sum)| {
                let figure = |quantity: i128, unpriced: i128, amount: i128| AggregateFigure {
                    quantity: i64::try_from(quantity).unwrap_or(i64::MAX),
                    unpriced_quantity: i64::try_from(unpriced).unwrap_or(i64::MAX),
                    value: money(amount),
                };
                ContractGroupTotals {
                    harvest_id,
                    product_id,
                    kind: if is_sale {
                        ContractKind::Sale
                    } else {
                        ContractKind::Purchase
                    },
                    open,
                    contracted: figure(sum[0], sum[1], sum[2]),
                    to_move: figure(sum[3], sum[4], sum[5]),
                    by_value: ValueLeft {
                        contracts: i64::try_from(sum[6]).unwrap_or(i64::MAX),
                        value: i64::try_from(sum[7]).unwrap_or(i64::MAX),
                    },
                }
            })
            .collect())
    }

    async fn tolerances(
        &self,
        _company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<
        HashMap<Uuid, (crate::enterprise::entities::partner_contract::Stamp, i64)>,
        RepositoryError,
    > {
        let state = self.state();
        Ok(ids
            .iter()
            .filter_map(|id| state.tolerances.get(id).map(|stamp| (*id, *stamp)))
            .collect())
    }

    async fn tolerance_percents(
        &self,
        _company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i32>, RepositoryError> {
        let state = self.state();
        Ok(ids
            .iter()
            .filter_map(|id| state.tolerance_percents.get(id).map(|value| (*id, *value)))
            .collect())
    }

    async fn people(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError> {
        let state = self.state();
        Ok(state
            .contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && ids.contains(&contract.id()))
            .flat_map(|contract| people_of(&state, contract))
            .collect())
    }

    async fn advances(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAdvanceLine>, RepositoryError> {
        let state = self.state();
        let mut lines: Vec<ContractAdvanceLine> = state
            .contract_advances
            .iter()
            .filter(|advance| {
                advance.company_id == company_id && contract_ids.contains(&advance.contract_id)
            })
            .filter_map(|advance| advance_line(&state, advance))
            .collect();
        lines.sort_by_key(|line| (line.paid_on, line.advance.created_at, line.advance.id));
        Ok(lines)
    }

    async fn advance(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError> {
        let state = self.state();
        Ok(state
            .contract_advances
            .iter()
            .find(|advance| advance.company_id == company_id && advance.id == id)
            .and_then(|advance| advance_line(&state, advance)))
    }

    async fn advance_of_offset(
        &self,
        company_id: Uuid,
        offset_id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError> {
        let id = self
            .state()
            .contract_advance_moves
            .iter()
            .find(|entry| entry.company_id == company_id && entry.takes(offset_id))
            .map(|entry| entry.advance_id);
        match id {
            Some(id) => self.advance(company_id, id).await,
            None => Ok(None),
        }
    }

    async fn advance_of_return(
        &self,
        company_id: Uuid,
        return_id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError> {
        let id = self
            .state()
            .contract_advance_moves
            .iter()
            .find(|entry| {
                entry.company_id == company_id && entry.id == return_id && entry.is_return()
            })
            .map(|entry| entry.advance_id);
        match id {
            Some(id) => self.advance(company_id, id).await,
            None => Ok(None),
        }
    }

    async fn advance_of_transaction(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<Option<AdvanceEntry>, RepositoryError> {
        let state = self.state();
        let advance = state.contract_advances.iter().find(|advance| {
            advance.company_id == company_id
                && advance.is_live()
                && advance.transaction_id == transaction_id
        });
        let returned = state.contract_advance_moves.iter().any(|entry| {
            entry.company_id == company_id
                && entry.is_live()
                && entry.target == AdvanceMoveTarget::Return { transaction_id }
        });
        Ok(advance
            .map(|advance| {
                if advance.linked {
                    AdvanceEntry::Linked
                } else {
                    AdvanceEntry::Registered
                }
            })
            .or(returned.then_some(AdvanceEntry::Returned)))
    }

    async fn load_watch(&self, company_id: Uuid) -> Result<Vec<LoadWatch>, RepositoryError> {
        let state = self.state();
        Ok(state
            .contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id
                    && contract.closed_at().is_none()
                    && !contract.is_removed()
            })
            .map(|contract| {
                let purchases = state
                    .purchases
                    .iter()
                    .filter(|purchase| {
                        purchase.contract_id() == Some(contract.id()) && counts(purchase.status())
                    })
                    .map(|purchase| (purchase.purchased_on(), purchase.quantity()));
                let sales = state
                    .sales
                    .iter()
                    .filter(|sale| stands_in(sale, contract.id()))
                    .map(|sale| (sale.sold_on(), sale.allocated_quantity_of(contract.id())))
                    .filter(|(_, quantity)| *quantity > 0);
                let loads: Vec<_> = purchases.chain(sales).collect();
                let marks = state
                    .contract_marks
                    .get(&contract.id())
                    .cloned()
                    .unwrap_or_default();
                LoadWatch {
                    contract_id: contract.id(),
                    over: contract.quantity().map_or(0, |quantity| {
                        loads.iter().map(|(_, grams)| grams).sum::<i64>() - quantity
                    }),
                    outside: loads
                        .iter()
                        .filter(|(on, _)| {
                            *on < contract.delivery_from() || *on > contract.delivery_until()
                        })
                        .map(|(_, quantity)| quantity)
                        .sum(),
                    last_load: loads.iter().map(|(on, _)| *on).max(),
                    over_seen: marks.over_seen,
                    outside_seen: marks.outside_seen,
                }
            })
            .collect())
    }

    async fn unseen_removals(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Removal>, RepositoryError> {
        let state = self.state();
        Ok(state
            .contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id)
            .filter_map(|contract| {
                let removed_at = contract.deleted_at().filter(|at| *at >= since)?;
                let marks = state.contract_marks.get(&contract.id())?;
                Some(Removal {
                    contract_id: contract.id(),
                    kind: contract.kind(),
                    number: contract.number().map(|number| number.as_str().to_string()),
                    partner_id: contract.partner_id(),
                    note: marks.removal.clone().filter(|_| !marks.removal_seen)?,
                    removed_at,
                })
            })
            .collect())
    }

    async fn removal_notes(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, RemovalNote>, RepositoryError> {
        let state = self.state();
        Ok(state
            .contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id
                    && contract.is_removed()
                    && ids.contains(&contract.id())
            })
            .map(|contract| {
                let marks = state.contract_marks.get(&contract.id());
                let note = marks.and_then(|marks| marks.removal.clone());
                (contract.id(), note.unwrap_or_default())
            })
            .collect())
    }

    async fn sale_candidates(
        &self,
        company_id: Uuid,
        buyer_id: Uuid,
        product_id: Uuid,
        harvest_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Contract>, RepositoryError> {
        let mut found: Vec<Contract> = self
            .state()
            .contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id
                    && contract.deleted_at().is_none()
                    && contract.closed_at().is_none()
                    && contract.quantity().is_some()
                    && contract.kind() == ContractKind::Sale
                    && contract.product_id() == product_id
                    && contract.harvest_id() == harvest_id
                    && contract.is_buyer(buyer_id)
            })
            .cloned()
            .collect();
        found.sort_by_key(|contract| {
            (
                contract.delivery_from(),
                contract.created_at(),
                contract.id(),
            )
        });
        found.truncate(usize::try_from(limit).unwrap_or(0));
        Ok(found)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state.purchases.iter().any(|purchase| {
            purchase.company_id() == company_id
                && purchase.contract_id() == Some(id)
                && counts(purchase.status())
        }) || state.sales.iter().any(|sale| {
            sale.company_id() == company_id && sale.is_allocated_to(id) && stands_in(sale, id)
        }) || state
            .fixations
            .iter()
            .any(|fixation| fixation.company_id() == company_id && fixation.contract_id() == id))
    }

    async fn sale_buyers(&self, company_id: Uuid, id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        let mut buyers: Vec<Uuid> = self
            .state()
            .sales
            .iter()
            .filter(|sale| {
                sale.company_id() == company_id
                    && sale.is_allocated_to(id)
                    && sale.status() != CommercialStatus::Canceled
            })
            .filter_map(|sale| sale.buyer_id())
            .collect();
        buyers.sort();
        buyers.dedup();
        Ok(buyers)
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

fn passes(state: &State, contract: &Contract, filter: &ContractFilter) -> bool {
    filter.kind.is_none_or(|kind| contract.kind() == kind)
        && filter.partner_id.is_none_or(|id| contract.is_buyer(id))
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
        && filter.advance_balance.is_none_or(|left| {
            state.contract_advances.iter().any(|advance| {
                advance.contract_id == contract.id()
                    && advance_line(state, advance).is_some_and(|line| line.balance() > 0)
            }) == left
        })
        && filter.complete.is_none_or(|complete| {
            contract
                .progress(delivered(state, contract), delivered_value(state, contract))
                .is_ge()
                == complete
        })
}

/// An undone load leaves the contract; a split sale keeps the parts its reversal kept.
fn counts(status: CommercialStatus) -> bool {
    !matches!(
        status,
        CommercialStatus::Canceled | CommercialStatus::Reverted
    )
}

fn stands_in(sale: &Sale, contract_id: Uuid) -> bool {
    sale.stands(
        sale.allocation_of(contract_id)
            .map(|allocation| allocation.id()),
    )
}

fn delivered_value(state: &State, contract: &Contract) -> i64 {
    match contract.kind() {
        ContractKind::Purchase => state
            .purchases
            .iter()
            .filter(|purchase| {
                purchase.contract_id() == Some(contract.id()) && counts(purchase.status())
            })
            .filter_map(|purchase| purchase.value())
            .sum(),
        ContractKind::Sale => allocated_items(state, contract)
            .filter_map(|item| item.value())
            .sum(),
    }
}

fn delivered(state: &State, contract: &Contract) -> i64 {
    match contract.kind() {
        ContractKind::Purchase => state
            .purchases
            .iter()
            .filter(|purchase| {
                purchase.company_id() == contract.company_id()
                    && purchase.contract_id() == Some(contract.id())
                    && counts(purchase.status())
            })
            .map(|purchase| purchase.quantity())
            .sum(),
        ContractKind::Sale => state
            .sales
            .iter()
            .filter(|sale| {
                sale.company_id() == contract.company_id() && stands_in(sale, contract.id())
            })
            .map(|sale| sale.allocated_quantity_of(contract.id()))
            .sum(),
    }
}

fn allocated_items<'a>(
    state: &'a State,
    contract: &'a Contract,
) -> impl Iterator<Item = &'a SaleItem> {
    state
        .sales
        .iter()
        .filter(move |sale| stands_in(sale, contract.id()))
        .flat_map(move |sale| {
            sale.allocations()
                .active()
                .iter()
                .filter(move |allocation| allocation.target_id() == contract.id())
                .flat_map(move |allocation| sale.allocation_items(allocation.id()))
        })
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
