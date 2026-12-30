use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::MovementKind;
use uuid::Uuid;

use crate::enterprise::value_objects::allocation::{
    Allocation, AllocationChange, AllocationLine, AllocationSource, Allocations,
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
    /// The part of a split sale the item is in, as stored; `None` otherwise.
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
            allocation_id: None,
        })
    }

    /// Only for reading: no write takes the part from the item.
    pub fn of(mut self, allocation_id: Option<Uuid>) -> Self {
        self.allocation_id = allocation_id;
        self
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

    pub fn is_priced(&self) -> bool {
        self.price_per_sack.is_some()
    }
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
        let mut items = record.items;
        if matches!(allocations.active(), [only] if only.quantity() == record.quantity) {
            for item in &mut items {
                item.allocation_id = None;
            }
        }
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
        let whole = self
            .whole_allocation()
            .is_some_and(|whole| whole.id() == allocation_id);
        self.items
            .iter()
            .filter(move |item| whole || item.allocation_id == Some(allocation_id))
    }

    /// The receivable and the commission of a sale given whole to a contract may still be under the
    /// sale itself, from before its allocation had its own: ADR 0037 R2 moves no row.
    pub fn holds_legacy_money(&self, allocation_id: Uuid) -> bool {
        self.whole_allocation_id() == Some(allocation_id)
    }

    pub fn allocation_value(&self, allocation_id: Uuid) -> Option<i64> {
        let items: Vec<&SaleItem> = self.allocation_items(allocation_id).collect();
        if items.is_empty() || !items.iter().all(|item| item.is_priced()) {
            return None;
        }
        cents(
            items
                .iter()
                .filter_map(|item| item.value())
                .map(i128::from)
                .sum(),
        )
        .ok()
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

    pub fn unallocated_quantity(&self) -> i64 {
        self.quantity
            - self
                .allocations
                .active()
                .iter()
                .map(Allocation::quantity)
                .sum::<i64>()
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

    /// Shared between contracts, or partly in one: this version would lose the parts on writing.
    pub fn check_not_split(&self) -> Result<(), DomainError> {
        if self.allocations.active().is_empty() || self.whole_allocation().is_some() {
            return Ok(());
        }
        Err(DomainError::Rule {
            code: "sale_split_locked",
            message: "Há uma venda dividida entre contratos envolvida, e nesta versão do sistema ela não pode ser alterada."
                .to_string(),
        })
    }

    pub fn is_split(&self) -> bool {
        self.check_not_split().is_err()
    }

    pub fn check_pending(&self) -> Result<(), DomainError> {
        self.check_not_split()?;
        if self.status == CommercialStatus::Pending {
            return Ok(());
        }
        Err(DomainError::Rule {
            code: "sale_not_pending",
            message: "Esta venda já tem preço ou foi cancelada.".to_string(),
        })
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
        Ok(())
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

    pub fn take_from_fixation(
        &mut self,
        fixation_id: Uuid,
        price_per_sack: i64,
        available: i64,
    ) -> Result<Option<SaleItem>, DomainError> {
        self.check_not_split()?;
        let Some(index) = self.items.iter().position(|item| !item.is_priced()) else {
            return Ok(None);
        };
        let unpriced = self.items[index].quantity;
        let taken = unpriced.min(available);
        if taken <= 0 {
            return Ok(None);
        }
        let item = SaleItem::priced(taken, price_per_sack, Some(fixation_id), None)?;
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

    pub fn cancel(&mut self) -> Result<(), DomainError> {
        self.check_pending()?;
        self.status = CommercialStatus::Canceled;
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
    fn a_split_sale_is_neither_priced_nor_changed() {
        let mut split = sale(MovementKind::Exit, None, 1_000);
        split
            .allocations
            .replace(
                &[AllocationLine {
                    target_id: Uuid::now_v7(),
                    quantity: 400,
                }],
                1_000,
                AllocationChange::replaced(None),
            )
            .unwrap();

        assert!(split.check_pending().is_err());
        assert!(
            split
                .take_from_fixation(Uuid::now_v7(), 6_000, 400)
                .is_err()
        );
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
        assert!(sale.allocation_items(whole.id()).eq(sale.items()));
        assert!(sale.allocation_items(Uuid::now_v7()).next().is_none());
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
            items: vec![SaleItem::unpriced(90_000_000)],
            status: CommercialStatus::Pending,
            version: 0,
            created_at: Utc::now(),
            grain_debt_action_id: None,
        })
        .unwrap();

        assert!(sale.whole_allocation().is_none());
        assert_eq!(sale.unallocated_quantity(), 60_000_000);
        assert_eq!(sale.allocated_quantity_of(contract_id), 30_000_000);
        assert!(sale.allocation_items(allocation_id).next().is_none());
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
    fn each_part_of_a_split_sale_is_read_from_its_own_items() {
        let mut split = sale(MovementKind::Exit, None, 90_000_000);
        split
            .allocations
            .replace(
                &[
                    AllocationLine {
                        target_id: Uuid::now_v7(),
                        quantity: 30_000_000,
                    },
                    AllocationLine {
                        target_id: Uuid::now_v7(),
                        quantity: 60_000_000,
                    },
                ],
                90_000_000,
                AllocationChange::replaced(None),
            )
            .unwrap();
        let parts: Vec<Uuid> = split.allocations.active().iter().map(|a| a.id()).collect();
        split.items = vec![
            SaleItem::priced(30_000_000, 13_000, None, None)
                .unwrap()
                .of(Some(parts[0])),
            SaleItem::unpriced(60_000_000).of(Some(parts[1])),
        ];

        assert_eq!(split.allocation_value(parts[0]), Some(6_500_000));
        assert_eq!(split.allocation_value(parts[1]), None);
        let unpriced = |part| -> i64 {
            split
                .allocation_items(part)
                .filter(|item| !item.is_priced())
                .map(SaleItem::quantity)
                .sum()
        };
        assert_eq!(unpriced(parts[0]), 0);
        assert_eq!(unpriced(parts[1]), 60_000_000);
        assert!(split.check_pending().is_err());
    }

    #[test]
    fn only_a_pending_sale_is_canceled_by_hand() {
        let mut sale = sale(MovementKind::Exit, Some(Uuid::now_v7()), 1);
        sale.cancel().unwrap();

        assert_eq!(sale.status(), CommercialStatus::Canceled);
        assert!(sale.cancel().is_err());
    }
}
