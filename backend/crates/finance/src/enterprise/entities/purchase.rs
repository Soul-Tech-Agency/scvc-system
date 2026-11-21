use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{non_negative, positive, within};
use crate::enterprise::value_objects::CommercialStatus;
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::rules::purchase_not_pending;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpotPrice {
    board_price_id: Uuid,
    board_price: i64,
    premium: i64,
}

impl SpotPrice {
    pub(crate) fn new(
        board_price_id: Uuid,
        board_price: i64,
        premium: i64,
    ) -> Result<Self, DomainError> {
        let board_price = positive("board_price", board_price)?;
        let premium = non_negative("premium", premium)?;
        board_price
            .checked_add(premium)
            .ok_or_else(|| DomainError::invalid("premium", "Valor grande demais."))
            .and_then(|price| within("premium", price))?;
        Ok(Self {
            board_price_id,
            board_price,
            premium,
        })
    }

    pub(crate) fn board_price_id(&self) -> Uuid {
        self.board_price_id
    }

    pub(crate) fn board_price(&self) -> i64 {
        self.board_price
    }

    pub(crate) fn premium(&self) -> i64 {
        self.premium
    }

    pub(crate) fn price_per_sack(&self) -> i64 {
        self.board_price + self.premium
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PurchaseItem {
    pub(crate) quantity: i64,
    pub(crate) price_per_sack: Option<i64>,
    pub(crate) board_price_id: Option<Uuid>,
    pub(crate) value: Option<i64>,
}

impl PurchaseItem {
    pub(crate) fn unpriced(quantity: i64) -> Self {
        Self {
            quantity,
            price_per_sack: None,
            board_price_id: None,
            value: None,
        }
    }

    pub(crate) fn priced(
        quantity: i64,
        price_per_sack: i64,
        board_price_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        let value = value_of(quantity, price_per_sack)
            .ok_or_else(|| DomainError::invalid("quantity", "Valor grande demais."))?;
        Ok(Self {
            quantity,
            price_per_sack: Some(price_per_sack),
            board_price_id,
            value: Some(value),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PurchaseDraft {
    pub(crate) producer_id: Uuid,
    pub(crate) product_id: Uuid,
    pub(crate) quantity: i64,
    pub(crate) purchased_on: NaiveDate,
    pub(crate) harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Purchase {
    id: Uuid,
    company_id: Uuid,
    draft: PurchaseDraft,
    spot_price: Option<SpotPrice>,
    contract_id: Option<Uuid>,
    items: Vec<PurchaseItem>,
    status: CommercialStatus,
    rejection_code: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
}

impl Purchase {
    pub(crate) fn new(
        company_id: Uuid,
        draft: PurchaseDraft,
        today: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        positive("quantity", draft.quantity)?;
        if draft.purchased_on > today {
            return Err(DomainError::invalid(
                "purchased_on",
                "A data da compra não pode estar no futuro.",
            ));
        }
        let items = vec![PurchaseItem::unpriced(draft.quantity)];
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            draft,
            spot_price: None,
            contract_id: None,
            items,
            status: CommercialStatus::Pending,
            rejection_code: None,
            version: 0,
            created_at: now,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        draft: PurchaseDraft,
        spot_price: Option<SpotPrice>,
        contract_id: Option<Uuid>,
        items: Vec<PurchaseItem>,
        status: CommercialStatus,
        rejection_code: Option<String>,
        version: i64,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        positive("quantity", draft.quantity)?;
        Ok(Self {
            id,
            company_id,
            draft,
            spot_price,
            contract_id,
            items,
            status,
            rejection_code,
            version,
            created_at,
        })
    }

    pub(crate) fn set_spot_price(
        &mut self,
        spot_price: Option<SpotPrice>,
    ) -> Result<(), DomainError> {
        if self.status != CommercialStatus::Pending {
            return Err(purchase_not_pending());
        }
        match spot_price {
            Some(spot) => {
                self.items = vec![PurchaseItem::priced(
                    self.draft.quantity,
                    spot.price_per_sack(),
                    Some(spot.board_price_id()),
                )?];
                self.status = CommercialStatus::Priced;
            }
            None => {
                self.items = vec![PurchaseItem::unpriced(self.draft.quantity)];
            }
        }
        self.spot_price = spot_price;
        Ok(())
    }

    pub(crate) fn undo(&mut self, keeps_title: bool) -> bool {
        if !matches!(
            self.status,
            CommercialStatus::Pending | CommercialStatus::Priced
        ) {
            return false;
        }
        self.status = if keeps_title {
            CommercialStatus::Reverted
        } else {
            CommercialStatus::Canceled
        };
        true
    }

    pub(crate) fn reject(&mut self, keeps_title: bool, code: &str) -> bool {
        if !self.undo(keeps_title) {
            return false;
        }
        self.rejection_code = Some(code.to_string());
        true
    }

    pub(crate) fn rejection_code(&self) -> Option<&str> {
        self.rejection_code.as_deref()
    }

    pub(crate) fn value(&self) -> Option<i64> {
        self.items
            .iter()
            .map(|item| item.value)
            .try_fold(0i64, |total, value| value.map(|v| total + v))
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn producer_id(&self) -> Uuid {
        self.draft.producer_id
    }

    pub(crate) fn product_id(&self) -> Uuid {
        self.draft.product_id
    }

    pub(crate) fn quantity(&self) -> i64 {
        self.draft.quantity
    }

    pub(crate) fn purchased_on(&self) -> NaiveDate {
        self.draft.purchased_on
    }

    pub(crate) fn harvest_id(&self) -> Option<Uuid> {
        self.draft.harvest_id
    }

    pub(crate) fn spot_price(&self) -> Option<SpotPrice> {
        self.spot_price
    }

    pub(crate) fn contract_id(&self) -> Option<Uuid> {
        self.contract_id
    }

    pub(crate) fn items(&self) -> &[PurchaseItem] {
        &self.items
    }

    pub(crate) fn status(&self) -> CommercialStatus {
        self.status
    }

    #[cfg(test)]
    pub(crate) fn stored(&self) -> Self {
        Self {
            version: self.version + 1,
            ..self.clone()
        }
    }

    pub(crate) fn version(&self) -> i64 {
        self.version
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::enterprise::entities::tests::date;

    pub(crate) fn purchase(company_id: Uuid, quantity: i64) -> Purchase {
        Purchase::new(
            company_id,
            PurchaseDraft {
                producer_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                quantity,
                purchased_on: date("2026-03-10"),
                harvest_id: None,
            },
            date("2026-03-10"),
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn starts_pending_with_one_unpriced_item_and_refuses_the_future() {
        let pending = purchase(Uuid::now_v7(), 21_600_000);
        assert_eq!(pending.status(), CommercialStatus::Pending);
        assert_eq!(pending.items(), &[PurchaseItem::unpriced(21_600_000)]);
        assert_eq!(pending.value(), None);
        let future = Purchase::new(
            Uuid::now_v7(),
            PurchaseDraft {
                producer_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                quantity: 1,
                purchased_on: date("2026-03-11"),
                harvest_id: None,
            },
            date("2026-03-10"),
            Utc::now(),
        );
        assert!(future.is_err());
    }

    #[test]
    fn a_spot_price_prices_it_at_the_lousa_plus_the_premium() {
        let mut bought = purchase(Uuid::now_v7(), 21_600_000);
        let board = Uuid::now_v7();
        bought
            .set_spot_price(Some(SpotPrice::new(board, 5_900, 200).unwrap()))
            .unwrap();
        assert_eq!(bought.status(), CommercialStatus::Priced);
        assert_eq!(bought.value(), Some(2_196_000));
        assert_eq!(bought.items()[0].board_price_id, Some(board));
        assert!(matches!(
            bought.set_spot_price(None),
            Err(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            })
        ));
    }

    #[test]
    fn undoing_cancels_or_reverts_once() {
        let mut bought = purchase(Uuid::now_v7(), 1_000);
        assert!(bought.undo(true));
        assert_eq!(bought.status(), CommercialStatus::Reverted);
        assert!(!bought.undo(false));
        let mut other = purchase(Uuid::now_v7(), 1_000);
        assert!(other.undo(false));
        assert_eq!(other.status(), CommercialStatus::Canceled);
        assert_eq!(other.rejection_code(), None);
    }

    #[test]
    fn rejecting_keeps_the_code_only_when_it_cancels_or_reverts() {
        let mut bought = purchase(Uuid::now_v7(), 1_000);
        assert!(bought.reject(false, "insufficient_stock"));
        assert_eq!(bought.status(), CommercialStatus::Canceled);
        assert_eq!(bought.rejection_code(), Some("insufficient_stock"));
        assert!(!bought.reject(true, "product_not_found"));
        assert_eq!(bought.rejection_code(), Some("insufficient_stock"));
        let mut paid = purchase(Uuid::now_v7(), 1_000);
        assert!(paid.reject(true, "owner_not_found"));
        assert_eq!(paid.status(), CommercialStatus::Reverted);
        assert_eq!(paid.rejection_code(), Some("owner_not_found"));
    }

    #[test]
    fn a_spot_price_over_the_money_limit_is_invalid() {
        use crate::enterprise::value_objects::money::MAX_AMOUNT;
        let field = |result: Result<SpotPrice, DomainError>| match result {
            Err(DomainError::Invalid { field, .. }) => Some(field),
            _ => None,
        };

        assert_eq!(
            field(SpotPrice::new(
                Uuid::now_v7(),
                5_900,
                9_223_372_036_854_775_000
            )),
            Some("premium")
        );
        assert_eq!(
            field(SpotPrice::new(Uuid::now_v7(), MAX_AMOUNT, 1)),
            Some("premium")
        );
        assert_eq!(
            SpotPrice::new(Uuid::now_v7(), MAX_AMOUNT - 1, 1)
                .ok()
                .map(|s| s.price_per_sack()),
            Some(MAX_AMOUNT)
        );
    }
}
