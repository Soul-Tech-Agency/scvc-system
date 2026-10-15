use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::money::{cents, value_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpotPrice {
    board_price_id: Uuid,
    board_price: i64,
    premium: i64,
}

impl SpotPrice {
    pub fn new(board_price_id: Uuid, board_price: i64, premium: i64) -> Result<Self, DomainError> {
        if premium < 0 {
            return Err(DomainError::Invalid {
                field: "premium",
                message: "O adicional não pode ser negativo.".to_string(),
            });
        }
        if board_price <= 0 {
            return Err(DomainError::Invalid {
                field: "board_price_id",
                message: "Lousa inválida.".to_string(),
            });
        }
        cents(i128::from(board_price) + i128::from(premium))?;
        Ok(Self {
            board_price_id,
            board_price,
            premium,
        })
    }

    pub fn board_price_id(&self) -> Uuid {
        self.board_price_id
    }

    pub fn board_price(&self) -> i64 {
        self.board_price
    }

    pub fn premium(&self) -> i64 {
        self.premium
    }

    pub fn price_per_sack(&self) -> i64 {
        self.board_price + self.premium
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurchaseItem {
    quantity: i64,
    price_per_sack: Option<i64>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
}

impl PurchaseItem {
    fn unpriced(quantity: i64) -> Self {
        Self {
            quantity,
            price_per_sack: None,
            board_price_id: None,
            value: None,
        }
    }

    pub fn restore(
        quantity: i64,
        price_per_sack: Option<i64>,
        board_price_id: Option<Uuid>,
        value: Option<i64>,
    ) -> Result<Self, DomainError> {
        if price_per_sack.is_some() != value.is_some()
            || (price_per_sack.is_none() && board_price_id.is_some())
        {
            return Err(DomainError::Invalid {
                field: "items",
                message: "Item da compra inválido.".to_string(),
            });
        }
        Ok(Self {
            quantity,
            price_per_sack,
            board_price_id,
            value,
        })
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn price_per_sack(&self) -> Option<i64> {
        self.price_per_sack
    }

    pub fn board_price_id(&self) -> Option<Uuid> {
        self.board_price_id
    }

    pub fn value(&self) -> Option<i64> {
        self.value
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purchase {
    id: Uuid,
    company_id: Uuid,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    purchased_on: NaiveDate,
    harvest_id: Option<Uuid>,
    spot_price: Option<SpotPrice>,
    contract_id: Option<Uuid>,
    item: PurchaseItem,
    status: CommercialStatus,
    stock_movement_id: Option<Uuid>,
    rejection_code: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct PurchaseDraft {
    pub company_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub purchased_on: NaiveDate,
    pub harvest_id: Option<Uuid>,
}

pub struct PurchaseRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub purchased_on: NaiveDate,
    pub harvest_id: Option<Uuid>,
    pub spot_price: Option<SpotPrice>,
    pub contract_id: Option<Uuid>,
    pub item: PurchaseItem,
    pub status: CommercialStatus,
    pub stock_movement_id: Option<Uuid>,
    pub rejection_code: Option<String>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

fn check_quantity(quantity: i64) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(DomainError::Invalid {
            field: "quantity",
            message: "A quantidade deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl Purchase {
    pub fn new(draft: PurchaseDraft) -> Result<Self, DomainError> {
        check_quantity(draft.quantity)?;
        if draft.purchased_on > today() {
            return Err(DomainError::Invalid {
                field: "purchased_on",
                message: "A data da compra não pode estar no futuro.".to_string(),
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            producer_id: draft.producer_id,
            product_id: draft.product_id,
            quantity: draft.quantity,
            purchased_on: draft.purchased_on,
            harvest_id: draft.harvest_id,
            spot_price: None,
            contract_id: None,
            item: PurchaseItem::unpriced(draft.quantity),
            status: CommercialStatus::Pending,
            stock_movement_id: None,
            rejection_code: None,
            version: 0,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: PurchaseRecord) -> Result<Self, DomainError> {
        check_quantity(record.quantity)?;
        if record.spot_price.is_some() && record.contract_id.is_some() {
            return Err(DomainError::Invalid {
                field: "contract_id",
                message: "Compra com lousa e contrato ao mesmo tempo.".to_string(),
            });
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            producer_id: record.producer_id,
            product_id: record.product_id,
            quantity: record.quantity,
            purchased_on: record.purchased_on,
            harvest_id: record.harvest_id,
            spot_price: record.spot_price,
            contract_id: record.contract_id,
            item: record.item,
            status: record.status,
            stock_movement_id: record.stock_movement_id,
            rejection_code: record.rejection_code,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn producer_id(&self) -> Uuid {
        self.producer_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn purchased_on(&self) -> NaiveDate {
        self.purchased_on
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn spot_price(&self) -> Option<SpotPrice> {
        self.spot_price
    }

    pub fn contract_id(&self) -> Option<Uuid> {
        self.contract_id
    }

    pub fn item(&self) -> &PurchaseItem {
        &self.item
    }

    pub fn status(&self) -> CommercialStatus {
        self.status
    }

    pub fn stock_movement_id(&self) -> Option<Uuid> {
        self.stock_movement_id
    }

    pub fn rejection_code(&self) -> Option<&str> {
        self.rejection_code.as_deref()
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

    pub fn value(&self) -> Option<i64> {
        self.item.value
    }

    pub fn check_pending(&self) -> Result<(), DomainError> {
        if self.status == CommercialStatus::Pending {
            return Ok(());
        }
        Err(DomainError::Rule {
            code: "purchase_not_pending",
            message: "Esta compra já tem preço ou foi cancelada.".to_string(),
        })
    }

    fn price(
        &mut self,
        price_per_sack: i64,
        board_price_id: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.check_pending()?;
        self.item = PurchaseItem {
            quantity: self.quantity,
            price_per_sack: Some(price_per_sack),
            board_price_id,
            value: Some(value_of(self.quantity, price_per_sack)?),
        };
        self.status = CommercialStatus::Priced;
        Ok(())
    }

    pub fn price_at_spot(&mut self, spot: SpotPrice) -> Result<(), DomainError> {
        self.price(spot.price_per_sack(), Some(spot.board_price_id()))?;
        self.spot_price = Some(spot);
        self.contract_id = None;
        Ok(())
    }

    pub fn price_by_contract(
        &mut self,
        contract_id: Uuid,
        price_per_sack: i64,
        board_price_id: Option<Uuid>,
    ) -> Result<(), DomainError> {
        self.price(price_per_sack, board_price_id)?;
        self.contract_id = Some(contract_id);
        self.spot_price = None;
        Ok(())
    }

    pub fn is_undone(&self) -> bool {
        matches!(
            self.status,
            CommercialStatus::Canceled | CommercialStatus::Reverted
        )
    }

    pub fn undo(&mut self, title_kept: bool, rejection_code: Option<&str>) {
        self.status = if title_kept {
            CommercialStatus::Reverted
        } else {
            CommercialStatus::Canceled
        };
        if let Some(code) = rejection_code {
            self.rejection_code = Some(code.to_string());
        }
    }

    pub fn record_movement(&mut self, movement_id: Uuid) {
        self.stock_movement_id = Some(movement_id);
    }
}

#[cfg(test)]
mod tests {
    use chrono::Days;

    use super::*;

    fn purchase(quantity: i64) -> Purchase {
        Purchase::new(PurchaseDraft {
            company_id: Uuid::now_v7(),
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            quantity,
            purchased_on: "2026-03-10".parse().unwrap(),
            harvest_id: None,
        })
        .unwrap()
    }

    #[test]
    fn a_new_purchase_waits_for_its_price() {
        let purchase = purchase(21_600_000);

        assert_eq!(purchase.status(), CommercialStatus::Pending);
        assert_eq!(purchase.item().quantity(), 21_600_000);
        assert_eq!(purchase.value(), None);
    }

    #[test]
    fn a_spot_price_is_the_board_price_plus_the_premium() {
        let mut purchase = purchase(21_600_000);
        let board_price_id = Uuid::now_v7();
        purchase
            .price_at_spot(SpotPrice::new(board_price_id, 5_900, 200).unwrap())
            .unwrap();

        assert_eq!(purchase.status(), CommercialStatus::Priced);
        assert_eq!(purchase.item().price_per_sack(), Some(6_100));
        assert_eq!(purchase.item().board_price_id(), Some(board_price_id));
        assert_eq!(purchase.value(), Some(2_196_000));
    }

    #[test]
    fn a_priced_purchase_is_not_priced_again() {
        let mut purchase = purchase(1_000);
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();

        assert!(matches!(
            purchase.price_by_contract(Uuid::now_v7(), 6_000, None),
            Err(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            })
        ));
    }

    #[test]
    fn a_purchase_is_not_in_the_future_and_has_a_quantity() {
        let tomorrow = today().checked_add_days(Days::new(1)).unwrap();
        for (quantity, purchased_on, field) in
            [(1, tomorrow, "purchased_on"), (0, today(), "quantity")]
        {
            match Purchase::new(PurchaseDraft {
                company_id: Uuid::now_v7(),
                producer_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                quantity,
                purchased_on,
                harvest_id: None,
            }) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }

    #[test]
    fn undoing_cancels_or_reverts_and_keeps_the_rejection_code() {
        let mut canceled = purchase(1_000);
        canceled.undo(false, Some("insufficient_stock"));
        let mut reverted = purchase(1_000);
        reverted.undo(true, None);

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(canceled.rejection_code(), Some("insufficient_stock"));
        assert_eq!(reverted.status(), CommercialStatus::Reverted);
        assert!(reverted.is_undone());
    }

    #[test]
    fn a_negative_premium_is_invalid() {
        assert!(matches!(
            SpotPrice::new(Uuid::now_v7(), 5_900, -1),
            Err(DomainError::Invalid {
                field: "premium",
                ..
            })
        ));
    }
}
