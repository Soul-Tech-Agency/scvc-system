use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::MovementKind;
use uuid::Uuid;

use crate::enterprise::value_objects::allocation::{
    Allocation, AllocationChange, AllocationDiff, AllocationLine, AllocationSource, Allocations,
};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::money::{cents, value_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaleItem {
    quantity: i64,
    price_per_sack: Option<i64>,
    fixation_id: Option<Uuid>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
    allocation_id: Option<Uuid>,
}

impl SaleItem {
    fn unpriced(quantity: i64) -> Self {
        Self {
            quantity,
            price_per_sack: None,
            fixation_id: None,
            board_price_id: None,
            value: None,
            allocation_id: None,
        }
    }

    fn of(mut self, allocation_id: Option<Uuid>) -> Self {
        self.allocation_id = allocation_id;
        self
    }

    fn priced(
        quantity: i64,
        price_per_sack: i64,
        fixation_id: Option<Uuid>,
        board_price_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            quantity,
            price_per_sack: Some(price_per_sack),
            fixation_id,
            board_price_id,
            value: Some(value_of(quantity, price_per_sack)?),
            allocation_id: None,
        })
    }

    pub fn restore(
        quantity: i64,
        price_per_sack: Option<i64>,
        fixation_id: Option<Uuid>,
        board_price_id: Option<Uuid>,
        value: Option<i64>,
        allocation_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        if quantity <= 0
            || price_per_sack.is_some() != value.is_some()
            || (price_per_sack.is_none() && (fixation_id.is_some() || board_price_id.is_some()))
        {
            return Err(DomainError::Invalid {
                field: "items",
                message: "Item da venda inválido.".to_string(),
            });
        }
        Ok(Self {
            quantity,
            price_per_sack,
            fixation_id,
            board_price_id,
            value,
            allocation_id,
        })
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn price_per_sack(&self) -> Option<i64> {
        self.price_per_sack
    }

    pub fn fixation_id(&self) -> Option<Uuid> {
        self.fixation_id
    }

    pub fn board_price_id(&self) -> Option<Uuid> {
        self.board_price_id
    }

    pub fn value(&self) -> Option<i64> {
        self.value
    }

    pub fn allocation_id(&self) -> Option<Uuid> {
        self.allocation_id
    }

    pub fn is_priced(&self) -> bool {
        self.price_per_sack.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemainderPricing {
    Keep,
    Unpriced,
    Typed(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleShares;

impl AllocationSource for SaleShares {
    const MAX_ALLOCATIONS: usize = 20;
    const EXCEEDS_CODE: &'static str = "allocation_exceeds_sale";
    const EXCEEDS_MESSAGE: &'static str = "A soma das alocações passa do peso do ticket.";
}

pub type SaleAllocation = Allocation;
pub type SaleAllocations = Allocations<SaleShares>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sale {
    id: Uuid,
    company_id: Uuid,
    movement_id: Uuid,
    movement_kind: MovementKind,
    ticket_id: Option<Uuid>,
    buyer_id: Option<Uuid>,
    product_id: Uuid,
    quantity: i64,
    sold_on: NaiveDate,
    occurred_at: DateTime<Utc>,
    harvest_id: Option<Uuid>,
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
    allocations: SaleAllocations,
    items: Vec<SaleItem>,
    status: CommercialStatus,
    version: i64,
    created_at: DateTime<Utc>,
    grain_debt_action_id: Option<Uuid>,
}

pub struct SaleDraft {
    pub company_id: Uuid,
    pub movement_id: Uuid,
    pub movement_kind: MovementKind,
    pub ticket_id: Option<Uuid>,
    pub buyer_id: Option<Uuid>,
    pub product_id: Uuid,
    pub quantity: i64,
    pub occurred_at: DateTime<Utc>,
    pub harvest_id: Option<Uuid>,
}

pub struct SaleRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
    pub movement_kind: MovementKind,
    pub ticket_id: Option<Uuid>,
    pub buyer_id: Option<Uuid>,
    pub product_id: Uuid,
    pub quantity: i64,
    pub sold_on: NaiveDate,
    pub occurred_at: DateTime<Utc>,
    pub harvest_id: Option<Uuid>,
    pub price_per_sack: Option<i64>,
    pub contract_id: Option<Uuid>,
    pub allocations: Vec<SaleAllocation>,
    pub items: Vec<SaleItem>,
    pub status: CommercialStatus,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub grain_debt_action_id: Option<Uuid>,
}

fn priced_value<'a>(mut items: impl Iterator<Item = &'a SaleItem>) -> Option<i64> {
    let mut total: i128 = 0;
    let mut any = false;
    for item in items.by_ref() {
        total += i128::from(item.value?);
        any = true;
    }
    if !any {
        return None;
    }
    cents(total).ok()
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn check(quantity: i64, movement_kind: MovementKind) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
    }
    if !matches!(movement_kind, MovementKind::Exit | MovementKind::Transfer) {
        return Err(invalid(
            "movement_kind",
            "Uma venda vem de uma saída ou de uma transferência.",
        ));
    }
    Ok(())
}

/// The stored items as the allocations read them. What doesn't add up is kept as it is stored: a
/// sale always opens, and [`Sale::reallocate`] refuses to change it.
fn assign_items(
    mut items: Vec<SaleItem>,
    active: &[SaleAllocation],
    quantity: i64,
) -> Vec<SaleItem> {
    for item in &mut items {
        item.allocation_id = item
            .allocation_id
            .filter(|id| active.iter().any(|allocation| allocation.id() == *id));
    }
    if let [whole] = active
        && whole.quantity() == quantity
        && items.iter().all(|item| item.allocation_id.is_none())
    {
        for item in &mut items {
            item.allocation_id = Some(whole.id());
        }
    }
    items
}

impl Sale {
    pub fn new(draft: SaleDraft) -> Result<Self, DomainError> {
        check(draft.quantity, draft.movement_kind)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            movement_id: draft.movement_id,
            movement_kind: draft.movement_kind,
            ticket_id: draft.ticket_id,
            buyer_id: draft.buyer_id,
            product_id: draft.product_id,
            quantity: draft.quantity,
            sold_on: date_of(draft.occurred_at),
            occurred_at: draft.occurred_at,
            harvest_id: draft.harvest_id,
            price_per_sack: None,
            contract_id: None,
            allocations: SaleAllocations::empty(),
            items: vec![SaleItem::unpriced(draft.quantity)],
            status: CommercialStatus::Pending,
            version: 0,
            created_at: Utc::now(),
            grain_debt_action_id: None,
        })
    }

    pub fn restore(record: SaleRecord) -> Result<Self, DomainError> {
        check(record.quantity, record.movement_kind)?;
        let items_quantity: i128 = record
            .items
            .iter()
            .map(|item| i128::from(item.quantity))
            .sum();
        if items_quantity != i128::from(record.quantity) {
            return Err(invalid(
                "items",
                "Os itens não somam a quantidade da venda.",
            ));
        }
        let allocations = SaleAllocations::restore(record.allocations, record.quantity)?;
        let items = assign_items(record.items, allocations.active(), record.quantity);
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            movement_id: record.movement_id,
            movement_kind: record.movement_kind,
            ticket_id: record.ticket_id,
            buyer_id: record.buyer_id,
            product_id: record.product_id,
            quantity: record.quantity,
            sold_on: record.sold_on,
            occurred_at: record.occurred_at,
            harvest_id: record.harvest_id,
            price_per_sack: record.price_per_sack,
            contract_id: record.contract_id,
            allocations,
            items,
            status: record.status,
            version: record.version,
            created_at: record.created_at,
            grain_debt_action_id: record.grain_debt_action_id,
        })
    }

    /// ADR 0046 R5.5: the sale of a grain-debt charge, priced at the typed price; set once, by
    /// the charge's movement.
    pub fn mark_grain_debt_charge(&mut self, action_id: Uuid) {
        self.grain_debt_action_id = Some(action_id);
    }

    pub fn grain_debt_action_id(&self) -> Option<Uuid> {
        self.grain_debt_action_id
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn movement_id(&self) -> Uuid {
        self.movement_id
    }

    pub fn movement_kind(&self) -> MovementKind {
        self.movement_kind
    }

    pub fn ticket_id(&self) -> Option<Uuid> {
        self.ticket_id
    }

    pub fn buyer_id(&self) -> Option<Uuid> {
        self.buyer_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn sold_on(&self) -> NaiveDate {
        self.sold_on
    }

    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn price_per_sack(&self) -> Option<i64> {
        self.price_per_sack
    }

    pub fn contract_id(&self) -> Option<Uuid> {
        self.contract_id
    }

    pub fn allocations(&self) -> &SaleAllocations {
        &self.allocations
    }

    pub fn whole_allocation_id(&self) -> Option<Uuid> {
        self.whole_allocation()
            .filter(|whole| Some(whole.target_id()) == self.contract_id)
            .map(Allocation::id)
    }

    pub fn whole_allocation(&self) -> Option<&SaleAllocation> {
        match self.allocations.active() {
            [only] if only.quantity() == self.quantity => Some(only),
            _ => None,
        }
    }

    pub fn allocation_items(&self, allocation_id: Uuid) -> impl Iterator<Item = &SaleItem> {
        self.items
            .iter()
            .filter(move |item| item.allocation_id == Some(allocation_id))
    }

    pub fn remainder_items(&self) -> impl Iterator<Item = &SaleItem> {
        self.items
            .iter()
            .filter(|item| item.allocation_id.is_none())
    }

    pub fn allocation_of(&self, contract_id: Uuid) -> Option<&SaleAllocation> {
        self.allocations
            .active()
            .iter()
            .find(|allocation| allocation.target_id() == contract_id)
    }

    /// The receivable and the commission of a sale given whole to a contract may still be under the
    /// sale itself, from before its allocation had its own: ADR 0037 R2 moves no row.
    pub fn holds_legacy_money(&self, allocation_id: Uuid) -> bool {
        self.whole_allocation_id() == Some(allocation_id)
    }

    pub fn allocation_value(&self, allocation_id: Uuid) -> Option<i64> {
        priced_value(self.allocation_items(allocation_id))
    }

    pub fn remainder_value(&self) -> Option<i64> {
        priced_value(self.remainder_items())
    }

    pub fn allocated_contract_ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.allocations.active().iter().map(Allocation::target_id)
    }

    #[cfg(test)]
    pub fn is_allocated_to(&self, contract_id: Uuid) -> bool {
        self.allocated_contract_ids().any(|id| id == contract_id)
    }

    #[cfg(test)]
    pub fn allocated_quantity_of(&self, contract_id: Uuid) -> i64 {
        self.allocations
            .active()
            .iter()
            .filter(|allocation| allocation.target_id() == contract_id)
            .map(Allocation::quantity)
            .sum()
    }

    /// What no contract takes. In a reverted sale the part whose money was reversed is left without
    /// a price and does not count: only what the reversal kept does.
    pub fn unallocated_quantity(&self) -> i64 {
        let free = self.quantity
            - self
                .allocations
                .active()
                .iter()
                .map(Allocation::quantity)
                .sum::<i64>();
        if self.status != CommercialStatus::Reverted {
            return free;
        }
        let kept: i64 = self
            .remainder_items()
            .filter(|item| item.is_priced())
            .map(SaleItem::quantity)
            .sum();
        free.min(kept)
    }

    pub fn items(&self) -> &[SaleItem] {
        &self.items
    }

    pub fn status(&self) -> CommercialStatus {
        self.status
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn is_fully_priced(&self) -> bool {
        self.items.iter().all(SaleItem::is_priced)
    }

    pub fn unpriced_quantity(&self) -> i64 {
        self.items
            .iter()
            .filter(|item| !item.is_priced())
            .map(SaleItem::quantity)
            .sum()
    }

    pub fn value(&self) -> Option<i64> {
        if !self.is_fully_priced() {
            return None;
        }
        cents(
            self.items
                .iter()
                .filter_map(SaleItem::value)
                .map(i128::from)
                .sum(),
        )
        .ok()
    }

    pub fn fixation_items(&self) -> impl Iterator<Item = &SaleItem> {
        self.items.iter().filter(|item| item.fixation_id.is_some())
    }

    pub fn is_priced_by_fixations(&self) -> bool {
        self.fixation_items().next().is_some()
    }

    #[cfg(test)]
    pub fn is_waiting_for_board_price(&self) -> bool {
        self.status == CommercialStatus::Pending
            && self.movement_kind == MovementKind::Transfer
            && self.price_per_sack.is_none()
            && self.allocations.active().is_empty()
    }

    pub fn is_undone(&self) -> bool {
        matches!(
            self.status,
            CommercialStatus::Canceled | CommercialStatus::Reverted
        )
    }

    pub fn check_pending(&self) -> Result<(), DomainError> {
        if self.status == CommercialStatus::Pending {
            return Ok(());
        }
        Err(DomainError::Rule {
            code: "sale_not_pending",
            message: "Esta venda já tem preço ou foi cancelada.".to_string(),
        })
    }

    /// A priced sale may still be split again; one canceled or undone never.
    pub fn check_divisible(&self) -> Result<(), DomainError> {
        match self.status {
            CommercialStatus::Pending | CommercialStatus::Priced => Ok(()),
            CommercialStatus::Canceled | CommercialStatus::Reverted => Err(DomainError::Rule {
                code: "sale_not_pending",
                message: "Esta venda foi cancelada ou desfeita: a divisão não muda mais."
                    .to_string(),
            }),
        }
    }

    pub fn set_buyer(&mut self, buyer_id: Uuid) -> Result<(), DomainError> {
        self.check_pending()?;
        self.buyer_id = Some(buyer_id);
        self.refresh_status();
        Ok(())
    }

    fn clear_pricing(&mut self) {
        self.items = vec![SaleItem::unpriced(self.quantity)];
        self.price_per_sack = None;
        self.contract_id = None;
    }

    fn allocate_whole(
        &mut self,
        contract_id: Option<Uuid>,
        by: Option<Uuid>,
    ) -> Result<(), DomainError> {
        let lines: Vec<AllocationLine> = contract_id
            .map(|target_id| AllocationLine {
                target_id,
                quantity: self.quantity,
            })
            .into_iter()
            .collect();
        self.allocations
            .replace(&lines, self.quantity, AllocationChange::replaced(by))?;
        let whole = self.whole_allocation().map(Allocation::id);
        for item in &mut self.items {
            item.allocation_id = whole;
        }
        Ok(())
    }

    /// The items of each allocation, and those of the remainder, add up to its quantity.
    fn items_match_allocations(&self) -> bool {
        let share = |allocation_id: Option<Uuid>| -> i128 {
            self.items
                .iter()
                .filter(|item| item.allocation_id == allocation_id)
                .map(|item| i128::from(item.quantity))
                .sum()
        };
        let active = self.allocations.active();
        let allocated: i128 = active
            .iter()
            .map(|allocation| i128::from(allocation.quantity()))
            .sum();
        active
            .iter()
            .all(|allocation| share(Some(allocation.id())) == i128::from(allocation.quantity()))
            && share(None) == i128::from(self.quantity) - allocated
    }

    pub fn reallocate(
        &mut self,
        lines: &[AllocationLine],
        prices: &HashMap<Uuid, Option<i64>>,
        remainder: RemainderPricing,
        change: AllocationChange,
    ) -> Result<AllocationDiff, DomainError> {
        if self.movement_kind == MovementKind::Transfer && !lines.is_empty() {
            return Err(invalid(
                "allocations",
                "Venda para produtor pela lousa não vai para contrato.",
            ));
        }
        if !self.items_match_allocations() {
            return Err(DomainError::Rule {
                code: "sale_split_mismatch",
                message: "Os itens gravados desta venda não somam as partes dos contratos. A divisão não pode ser mudada até a venda ser corrigida.".to_string(),
            });
        }
        let remainder_before = self.unallocated_quantity();
        let diff = self.allocations.replace(lines, self.quantity, change)?;
        let created: HashSet<Uuid> = diff.created.iter().map(Allocation::id).collect();
        let mut items = Vec::with_capacity(self.items.len());
        for allocation in self.allocations.active() {
            if !created.contains(&allocation.id()) {
                items.extend(self.allocation_items(allocation.id()).copied());
                continue;
            }
            let item = match prices.get(&allocation.target_id()).copied().flatten() {
                Some(price) => SaleItem::priced(allocation.quantity(), price, None, None)?,
                None => SaleItem::unpriced(allocation.quantity()),
            };
            items.push(item.of(Some(allocation.id())));
        }
        let left = self.unallocated_quantity();
        let price_per_sack = match remainder {
            RemainderPricing::Typed(price) => {
                if left == 0 {
                    return Err(invalid(
                        "remainder_price_per_sack",
                        "Não há quantidade sem contrato para esse preço.",
                    ));
                }
                if price <= 0 {
                    return Err(invalid(
                        "remainder_price_per_sack",
                        "O preço por saca deve ser maior que zero.",
                    ));
                }
                items.push(SaleItem::priced(left, price, None, None)?);
                Some(price)
            }
            RemainderPricing::Keep if left > 0 && left == remainder_before => {
                items.extend(self.remainder_items().copied());
                self.price_per_sack
            }
            _ => {
                if left > 0 {
                    items.push(SaleItem::unpriced(left));
                }
                None
            }
        };
        self.items = items;
        self.price_per_sack = price_per_sack;
        self.contract_id = self.whole_allocation().map(Allocation::target_id);
        self.recompute_status();
        Ok(diff)
    }

    pub fn price_typed(
        &mut self,
        price_per_sack: i64,
        by: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        if price_per_sack <= 0 {
            return Err(invalid(
                "price_per_sack",
                "O preço por saca deve ser maior que zero.",
            ));
        }
        self.clear_pricing();
        self.items = vec![SaleItem::priced(self.quantity, price_per_sack, None, None)?];
        self.price_per_sack = Some(price_per_sack);
        self.allocate_whole(None, by)?;
        self.refresh_status();
        Ok(())
    }

    #[cfg(test)]
    pub fn price_by_fixed_contract(
        &mut self,
        contract_id: Uuid,
        price_per_sack: i64,
        by: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        self.clear_pricing();
        self.items = vec![SaleItem::priced(self.quantity, price_per_sack, None, None)?];
        self.contract_id = Some(contract_id);
        self.allocate_whole(Some(contract_id), by)?;
        self.refresh_status();
        Ok(())
    }

    #[cfg(test)]
    pub fn allocate_to_be_fixed(
        &mut self,
        contract_id: Uuid,
        by: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        self.clear_pricing();
        self.contract_id = Some(contract_id);
        self.allocate_whole(Some(contract_id), by)
    }

    pub fn price_by_lousa_contract(
        &mut self,
        contract_id: Uuid,
        board_price_id: Uuid,
        price_per_sack: i64,
        by: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        self.clear_pricing();
        self.items = vec![SaleItem::priced(
            self.quantity,
            price_per_sack,
            None,
            Some(board_price_id),
        )?];
        self.contract_id = Some(contract_id);
        self.allocate_whole(Some(contract_id), by)?;
        self.refresh_status();
        Ok(())
    }

    pub fn price_at_board(
        &mut self,
        board_price_id: Uuid,
        board_price: i64,
        markup: i64,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        let price = cents(i128::from(board_price) + i128::from(markup))?;
        self.clear_pricing();
        self.items = vec![SaleItem::priced(
            self.quantity,
            price,
            None,
            Some(board_price_id),
        )?];
        self.allocate_whole(None, None)?;
        self.refresh_status();
        Ok(())
    }

    pub fn price_from_fixation(
        &mut self,
        contract_id: Uuid,
        fixation_id: Uuid,
        price_per_sack: i64,
        available: i64,
    ) -> Result<Option<SaleItem>, DomainError> {
        let Some(allocation_id) = self.allocation_of(contract_id).map(Allocation::id) else {
            return Ok(None);
        };
        self.take_into(Some(allocation_id), fixation_id, price_per_sack, available)
    }

    #[cfg(test)]
    pub fn take_from_fixation(
        &mut self,
        fixation_id: Uuid,
        price_per_sack: i64,
        available: i64,
    ) -> Result<Option<SaleItem>, DomainError> {
        let allocation_id = self
            .items
            .iter()
            .find(|item| !item.is_priced())
            .and_then(|item| item.allocation_id);
        self.take_into(allocation_id, fixation_id, price_per_sack, available)
    }

    fn take_into(
        &mut self,
        allocation_id: Option<Uuid>,
        fixation_id: Uuid,
        price_per_sack: i64,
        available: i64,
    ) -> Result<Option<SaleItem>, DomainError> {
        let Some(index) = self
            .items
            .iter()
            .position(|item| !item.is_priced() && item.allocation_id == allocation_id)
        else {
            return Ok(None);
        };
        let unpriced = self.items[index].quantity;
        let taken = unpriced.min(available);
        if taken <= 0 {
            return Ok(None);
        }
        let item =
            SaleItem::priced(taken, price_per_sack, Some(fixation_id), None)?.of(allocation_id);
        if taken == unpriced {
            self.items[index] = item;
        } else {
            self.items[index].quantity = unpriced - taken;
            self.items.insert(index, item);
        }
        self.refresh_status();
        Ok(Some(item))
    }

    fn refresh_status(&mut self) {
        if self.status == CommercialStatus::Pending
            && self.buyer_id.is_some()
            && self.is_fully_priced()
        {
            self.status = CommercialStatus::Priced;
        }
    }

    fn recompute_status(&mut self) {
        if self.status == CommercialStatus::Priced {
            self.status = CommercialStatus::Pending;
        }
        self.refresh_status();
    }

    pub fn cancel(&mut self) -> Result<(), DomainError> {
        self.check_pending()?;
        self.status = CommercialStatus::Canceled;
        Ok(())
    }

    /// Whether a share still counts in its contract and fixations: an undone load leaves them, but
    /// for the parts a split one kept.
    pub fn stands(&self, allocation_id: Option<Uuid>) -> bool {
        match self.status {
            CommercialStatus::Canceled => false,
            CommercialStatus::Reverted => self.allocations.active().iter().any(|allocation| {
                Some(allocation.id()) == allocation_id && allocation.quantity() < self.quantity
            }),
            CommercialStatus::Pending | CommercialStatus::Priced => true,
        }
    }

    /// The items a fixation priced go back to waiting for a price, joined to what their share
    /// already had waiting.
    pub fn release_fixation(&mut self, fixation_id: Uuid) {
        let mut items: Vec<SaleItem> = Vec::with_capacity(self.items.len());
        for mut item in std::mem::take(&mut self.items) {
            if item.fixation_id == Some(fixation_id) {
                item = SaleItem::unpriced(item.quantity).of(item.allocation_id);
            }
            match items.iter_mut().find(|other| {
                !item.is_priced() && !other.is_priced() && other.allocation_id == item.allocation_id
            }) {
                Some(other) => other.quantity += item.quantity,
                None => items.push(item),
            }
        }
        self.items = items;
        self.recompute_status();
    }

    /// Ends the shares of an undone load whose money was reversed, so that only the `standing`
    /// ones count in their contracts and fixations; what the others took, and the remainder unless
    /// `remainder_kept`, is left with neither contract nor price. A whole load on one contract is
    /// no split and stays as it is.
    pub fn end_undone_shares(
        &mut self,
        standing: &[Uuid],
        remainder_kept: bool,
        by: Option<Uuid>,
    ) -> Result<(), DomainError> {
        if self.whole_allocation().is_some() {
            return Ok(());
        }
        let lines: Vec<AllocationLine> = self
            .allocations
            .active()
            .iter()
            .filter(|allocation| standing.contains(&allocation.id()))
            .map(|allocation| AllocationLine {
                target_id: allocation.target_id(),
                quantity: allocation.quantity(),
            })
            .collect();
        let diff =
            self.allocations
                .replace(&lines, self.quantity, AllocationChange::replaced(by))?;
        for ended in &diff.ended {
            self.items
                .retain(|item| item.allocation_id != Some(ended.id()));
            self.items.push(SaleItem::unpriced(ended.quantity()));
        }
        if !remainder_kept {
            self.price_per_sack = None;
            for item in &mut self.items {
                if item.allocation_id.is_none() {
                    *item = SaleItem::unpriced(item.quantity);
                }
            }
        }
        Ok(())
    }

    pub fn undo(&mut self, title_kept: bool) {
        self.status = if title_kept {
            CommercialStatus::Reverted
        } else {
            CommercialStatus::Canceled
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sale(kind: MovementKind, buyer_id: Option<Uuid>, quantity: i64) -> Sale {
        Sale::new(SaleDraft {
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            movement_kind: kind,
            ticket_id: None,
            buyer_id,
            product_id: Uuid::now_v7(),
            quantity,
            occurred_at: "2026-03-11T01:00:00Z".parse().unwrap(),
            harvest_id: None,
        })
        .unwrap()
    }

    #[test]
    fn a_new_sale_waits_with_one_unpriced_item_on_its_brasilia_date() {
        let sale = sale(MovementKind::Exit, None, 30_000_000);

        assert_eq!(sale.status(), CommercialStatus::Pending);
        assert_eq!(sale.sold_on(), "2026-03-10".parse::<NaiveDate>().unwrap());
        assert_eq!(sale.unpriced_quantity(), 30_000_000);
        assert_eq!(sale.value(), None);
    }

    #[test]
    fn only_exits_and_transfers_are_sales() {
        assert!(matches!(
            Sale::new(SaleDraft {
                company_id: Uuid::now_v7(),
                movement_id: Uuid::now_v7(),
                movement_kind: MovementKind::Loss,
                ticket_id: None,
                buyer_id: None,
                product_id: Uuid::now_v7(),
                quantity: 1,
                occurred_at: Utc::now(),
                harvest_id: None,
            }),
            Err(DomainError::Invalid {
                field: "movement_kind",
                ..
            })
        ));
    }

    #[test]
    fn a_typed_price_prices_it_only_with_a_buyer() {
        let mut sale = sale(MovementKind::Exit, None, 30_000_000);
        sale.price_typed(6_500, None).unwrap();
        assert_eq!(sale.status(), CommercialStatus::Pending);

        sale.set_buyer(Uuid::now_v7()).unwrap();

        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.value(), Some(3_250_000));
        assert!(matches!(
            sale.price_typed(1, None),
            Err(DomainError::Rule {
                code: "sale_not_pending",
                ..
            })
        ));
    }

    #[test]
    fn fixations_price_the_unpriced_part_in_portions() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        let contract_id = Uuid::now_v7();
        sale.allocate_to_be_fixed(contract_id, None).unwrap();
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();

        let taken = sale
            .take_from_fixation(first, 13_000, 60_000_000)
            .unwrap()
            .unwrap();
        assert_eq!(taken.quantity(), 60_000_000);
        assert_eq!(taken.value(), Some(13_000_000));
        assert_eq!(sale.status(), CommercialStatus::Pending);
        assert_eq!(sale.unpriced_quantity(), 30_000_000);

        let rest = sale
            .take_from_fixation(second, 13_500, 60_000_000)
            .unwrap()
            .unwrap();
        assert_eq!(rest.quantity(), 30_000_000);
        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.items().len(), 2);
        assert_eq!(sale.value(), Some(13_000_000 + 6_750_000));
        assert!(sale.take_from_fixation(second, 1, 1).unwrap().is_none());
        assert!(sale.is_priced_by_fixations());
    }

    #[test]
    fn a_transfer_to_a_producer_waits_for_the_board_price_and_takes_the_markup() {
        let mut sale = sale(MovementKind::Transfer, Some(Uuid::now_v7()), 60_000);
        assert!(sale.is_waiting_for_board_price());

        sale.price_at_board(Uuid::now_v7(), 12_000, 1_000).unwrap();

        assert_eq!(sale.items()[0].price_per_sack(), Some(13_000));
        assert_eq!(sale.value(), Some(13_000));
        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert!(!sale.is_waiting_for_board_price());
    }

    #[test]
    fn a_whole_allocation_holds_every_item_and_leaves_nothing_unallocated() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        assert_eq!(sale.unallocated_quantity(), 90_000_000);
        assert!(sale.whole_allocation().is_none());
        let contract_id = Uuid::now_v7();

        sale.price_by_fixed_contract(contract_id, 13_000, None)
            .unwrap();

        let whole = sale.whole_allocation().unwrap().clone();
        assert_eq!(whole.target_id(), contract_id);
        assert_eq!(sale.unallocated_quantity(), 0);
        assert!(sale.allocation_items(whole.id()).eq(sale.items().iter()));
        assert_eq!(sale.allocation_items(Uuid::now_v7()).count(), 0);
        assert!(sale.is_allocated_to(contract_id));
        assert_eq!(sale.allocated_quantity_of(contract_id), 90_000_000);
        assert_eq!(sale.allocated_quantity_of(Uuid::now_v7()), 0);
    }

    #[test]
    fn a_partial_allocation_answers_its_remainder_and_is_not_whole() {
        let contract_id = Uuid::now_v7();
        let allocation =
            Allocation::restore(Uuid::now_v7(), contract_id, 30_000_000, 1, Utc::now(), None);
        let allocation_id = allocation.id();
        let sale = Sale::restore(SaleRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: None,
            product_id: Uuid::now_v7(),
            quantity: 90_000_000,
            sold_on: "2026-03-10".parse().unwrap(),
            occurred_at: Utc::now(),
            harvest_id: None,
            price_per_sack: None,
            contract_id: None,
            allocations: vec![allocation],
            items: vec![
                SaleItem::unpriced(30_000_000).of(Some(allocation_id)),
                SaleItem::unpriced(60_000_000),
            ],
            status: CommercialStatus::Pending,
            version: 0,
            created_at: Utc::now(),
            grain_debt_action_id: None,
        })
        .unwrap();

        assert!(sale.whole_allocation().is_none());
        assert_eq!(sale.unallocated_quantity(), 60_000_000);
        assert_eq!(sale.allocated_quantity_of(contract_id), 30_000_000);
        assert_eq!(sale.allocation_items(allocation_id).count(), 1);
        assert_eq!(sale.remainder_items().count(), 1);
    }

    fn record(allocations: Vec<Allocation>, items: Vec<SaleItem>) -> SaleRecord {
        SaleRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(Uuid::now_v7()),
            product_id: Uuid::now_v7(),
            quantity: 90_000_000,
            sold_on: "2026-03-10".parse().unwrap(),
            occurred_at: Utc::now(),
            harvest_id: None,
            price_per_sack: None,
            contract_id: None,
            allocations,
            items,
            status: CommercialStatus::Pending,
            version: 0,
            created_at: Utc::now(),
            grain_debt_action_id: None,
        }
    }

    #[test]
    fn items_saved_without_their_whole_allocation_are_read_as_its_items() {
        let whole = Allocation::restore(
            Uuid::now_v7(),
            Uuid::now_v7(),
            90_000_000,
            1,
            Utc::now(),
            None,
        );
        let whole_id = whole.id();

        let sale =
            Sale::restore(record(vec![whole], vec![SaleItem::unpriced(90_000_000)])).unwrap();

        assert_eq!(sale.allocation_items(whole_id).count(), 1);
        assert_eq!(sale.remainder_items().count(), 0);
    }

    #[test]
    fn items_that_do_not_add_up_to_their_allocation_load_and_refuse_a_new_split() {
        let share = Allocation::restore(
            Uuid::now_v7(),
            Uuid::now_v7(),
            30_000_000,
            1,
            Utc::now(),
            None,
        );
        let share_id = share.id();

        let mut sale = Sale::restore(record(
            vec![share],
            vec![
                SaleItem::unpriced(40_000_000).of(Some(share_id)),
                SaleItem::unpriced(50_000_000),
            ],
        ))
        .unwrap();
        let loaded = sale.clone();

        let refused = sale.reallocate(
            &[],
            &HashMap::new(),
            RemainderPricing::Unpriced,
            AllocationChange::replaced(None),
        );

        assert!(matches!(
            refused,
            Err(DomainError::Rule {
                code: "sale_split_mismatch",
                ..
            })
        ));
        assert_eq!(sale, loaded);
        assert_eq!(sale.items().len(), 2);
    }

    fn line(target_id: Uuid, quantity: i64) -> AllocationLine {
        AllocationLine {
            target_id,
            quantity,
        }
    }

    #[test]
    fn a_split_prices_each_share_by_its_contract_and_leaves_the_rest_unpriced() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 75_000_000);
        let fixed = Uuid::now_v7();
        let to_be_fixed = Uuid::now_v7();
        let prices = HashMap::from([(fixed, Some(12_000)), (to_be_fixed, None)]);

        let diff = sale
            .reallocate(
                &[line(fixed, 17_219_400), line(to_be_fixed, 50_000_000)],
                &prices,
                RemainderPricing::Unpriced,
                AllocationChange::replaced(None),
            )
            .unwrap();

        assert_eq!(diff.created.len(), 2);
        let first = sale.allocation_of(fixed).unwrap().id();
        let second = sale.allocation_of(to_be_fixed).unwrap().id();
        assert_eq!(sale.allocation_value(first), Some(3_443_880));
        assert_eq!(sale.allocation_value(second), None);
        assert_eq!(sale.unallocated_quantity(), 7_780_600);
        assert_eq!(sale.unpriced_quantity(), 57_780_600);
        assert_eq!(sale.contract_id(), None);
        assert_eq!(sale.status(), CommercialStatus::Pending);
    }

    #[test]
    fn an_undone_share_of_a_split_ends_and_a_whole_load_never_does() {
        let (kept, undone) = (Uuid::now_v7(), Uuid::now_v7());
        let prices = HashMap::from([(kept, Some(12_000)), (undone, Some(12_500))]);
        let mut split = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        split
            .reallocate(
                &[line(undone, 30_000_000), line(kept, 50_000_000)],
                &prices,
                RemainderPricing::Unpriced,
                AllocationChange::replaced(None),
            )
            .unwrap();
        let standing = split.allocation_of(kept).unwrap().id();
        let mut whole = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        whole
            .reallocate(
                &[line(kept, 90_000_000)],
                &prices,
                RemainderPricing::Unpriced,
                AllocationChange::replaced(None),
            )
            .unwrap();
        let before = whole.clone();

        split.end_undone_shares(&[standing], false, None).unwrap();
        whole.end_undone_shares(&[], false, None).unwrap();

        assert_eq!(split.allocations().active().len(), 1);
        assert_eq!(split.allocation_of(kept).unwrap().id(), standing);
        assert_eq!(split.allocation_value(standing), Some(10_000_000));
        assert_eq!(split.unallocated_quantity(), 40_000_000);
        assert_eq!(split.unpriced_quantity(), 40_000_000);
        assert_eq!(whole, before);
    }

    #[test]
    fn a_reverted_sale_leaves_unallocated_only_the_remainder_its_reversal_kept() {
        let contract = Uuid::now_v7();
        let mut split = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        split
            .reallocate(
                &[line(contract, 60_000_000)],
                &HashMap::from([(contract, Some(12_000))]),
                RemainderPricing::Typed(6_000),
                AllocationChange::replaced(None),
            )
            .unwrap();
        let share = split.allocation_of(contract).unwrap().id();
        let mut remainder_reversed = split.clone();
        let mut share_reversed = split;

        remainder_reversed
            .end_undone_shares(&[share], false, None)
            .unwrap();
        remainder_reversed.undo(true);
        share_reversed.end_undone_shares(&[], true, None).unwrap();
        share_reversed.undo(true);

        assert_eq!(remainder_reversed.unallocated_quantity(), 0);
        assert_eq!(remainder_reversed.allocation_value(share), Some(12_000_000));
        assert_eq!(remainder_reversed.remainder_value(), None);
        assert_eq!(remainder_reversed.price_per_sack(), None);
        assert_eq!(share_reversed.price_per_sack(), Some(6_000));
        assert_eq!(share_reversed.unallocated_quantity(), 30_000_000);
        assert_eq!(share_reversed.unpriced_quantity(), 60_000_000);

        let once = remainder_reversed.clone();
        remainder_reversed
            .end_undone_shares(&[share], false, None)
            .unwrap();
        remainder_reversed.undo(true);
        assert_eq!(remainder_reversed, once);
    }

    #[test]
    fn a_typed_remainder_price_with_every_share_priced_prices_the_sale() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        let fixed = Uuid::now_v7();

        sale.reallocate(
            &[line(fixed, 60_000_000)],
            &HashMap::from([(fixed, Some(12_000))]),
            RemainderPricing::Typed(6_000),
            AllocationChange::replaced(None),
        )
        .unwrap();

        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.price_per_sack(), Some(6_000));
        assert_eq!(sale.remainder_value(), Some(3_000_000));
        assert_eq!(sale.value(), Some(12_000_000 + 3_000_000));
    }

    #[test]
    fn a_remainder_price_needs_a_remainder() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        let fixed = Uuid::now_v7();

        assert!(matches!(
            sale.reallocate(
                &[line(fixed, 90_000_000)],
                &HashMap::from([(fixed, Some(12_000))]),
                RemainderPricing::Typed(6_000),
                AllocationChange::replaced(None),
            ),
            Err(DomainError::Invalid {
                field: "remainder_price_per_sack",
                ..
            })
        ));
    }

    #[test]
    fn a_whole_share_is_mirrored_in_the_contract_and_unpricing_a_part_makes_it_pending_again() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        let fixed = Uuid::now_v7();
        let prices = HashMap::from([(fixed, Some(12_000))]);
        sale.reallocate(
            &[line(fixed, 90_000_000)],
            &prices,
            RemainderPricing::Unpriced,
            AllocationChange::replaced(None),
        )
        .unwrap();
        assert_eq!(sale.contract_id(), Some(fixed));
        assert_eq!(sale.status(), CommercialStatus::Priced);

        sale.reallocate(
            &[line(fixed, 30_000_000)],
            &prices,
            RemainderPricing::Unpriced,
            AllocationChange::replaced(None),
        )
        .unwrap();

        assert_eq!(sale.contract_id(), None);
        assert_eq!(sale.status(), CommercialStatus::Pending);
    }

    #[test]
    fn an_unchanged_share_keeps_its_items_and_a_kept_remainder_its_price() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        let to_be_fixed = Uuid::now_v7();
        let prices = HashMap::from([(to_be_fixed, None)]);
        sale.reallocate(
            &[line(to_be_fixed, 60_000_000)],
            &prices,
            RemainderPricing::Typed(6_000),
            AllocationChange::replaced(None),
        )
        .unwrap();
        sale.price_from_fixation(to_be_fixed, Uuid::now_v7(), 13_000, 30_000_000)
            .unwrap()
            .unwrap();
        let before = sale.clone();

        let diff = sale
            .reallocate(
                &[line(to_be_fixed, 60_000_000)],
                &prices,
                RemainderPricing::Keep,
                AllocationChange::replaced(None),
            )
            .unwrap();

        assert_eq!(diff.kept.len(), 1);
        assert_eq!(sale.items(), before.items());
        assert_eq!(sale.price_per_sack(), Some(6_000));
    }

    #[test]
    fn a_fixation_prices_only_the_share_of_its_contract() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();
        sale.reallocate(
            &[line(first, 30_000_000), line(second, 60_000_000)],
            &HashMap::from([(first, None), (second, None)]),
            RemainderPricing::Unpriced,
            AllocationChange::replaced(None),
        )
        .unwrap();

        let taken = sale
            .price_from_fixation(second, Uuid::now_v7(), 13_000, 90_000_000)
            .unwrap()
            .unwrap();

        let second_id = sale.allocation_of(second).unwrap().id();
        assert_eq!(taken.quantity(), 60_000_000);
        assert_eq!(taken.allocation_id(), Some(second_id));
        assert_eq!(sale.unpriced_quantity(), 30_000_000);
        assert!(
            sale.price_from_fixation(Uuid::now_v7(), Uuid::now_v7(), 1, 1)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_sale_to_a_producer_is_never_allocated() {
        let mut sale = sale(MovementKind::Transfer, Some(Uuid::now_v7()), 60_000);

        assert!(matches!(
            sale.reallocate(
                &[line(Uuid::now_v7(), 60_000)],
                &HashMap::new(),
                RemainderPricing::Unpriced,
                AllocationChange::replaced(None),
            ),
            Err(DomainError::Invalid {
                field: "allocations",
                ..
            })
        ));
    }

    #[test]
    fn an_allocation_is_valued_only_once_every_gram_of_it_is_priced() {
        let mut fixed = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        fixed
            .price_by_fixed_contract(Uuid::now_v7(), 13_000, None)
            .unwrap();
        let whole = fixed.whole_allocation_id().unwrap();
        let mut to_be_fixed = sale(MovementKind::Exit, Some(Uuid::now_v7()), 90_000_000);
        to_be_fixed
            .allocate_to_be_fixed(Uuid::now_v7(), None)
            .unwrap();
        let waiting = to_be_fixed.whole_allocation_id().unwrap();

        assert_eq!(fixed.allocation_value(whole), fixed.value());
        assert_eq!(fixed.allocation_value(whole), Some(19_500_000));
        assert_eq!(fixed.allocation_value(Uuid::now_v7()), None);
        assert_eq!(to_be_fixed.allocation_value(waiting), None);
    }

    #[test]
    fn only_a_pending_sale_is_canceled_by_hand() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 1);
        sale.cancel().unwrap();

        assert_eq!(sale.status(), CommercialStatus::Canceled);
        assert!(sale.cancel().is_err());
    }
}
