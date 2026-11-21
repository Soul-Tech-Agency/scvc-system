use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::positive;
use crate::enterprise::value_objects::brasilia;
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::rules::sale_not_pending;
use crate::enterprise::value_objects::{CommercialStatus, SaleSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SaleItem {
    pub(crate) quantity: i64,
    pub(crate) price_per_sack: Option<i64>,
    pub(crate) fixation_id: Option<Uuid>,
    pub(crate) board_price_id: Option<Uuid>,
    pub(crate) value: Option<i64>,
}

impl SaleItem {
    pub(crate) fn unpriced(quantity: i64) -> Self {
        Self {
            quantity,
            price_per_sack: None,
            fixation_id: None,
            board_price_id: None,
            value: None,
        }
    }

    fn priced(
        quantity: i64,
        price_per_sack: i64,
        board_price_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        let value = value_of(quantity, price_per_sack)
            .ok_or_else(|| DomainError::invalid("price_per_sack", "Valor grande demais."))?;
        Ok(Self {
            quantity,
            price_per_sack: Some(price_per_sack),
            fixation_id: None,
            board_price_id,
            value: Some(value),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SaleDraft {
    pub(crate) movement_id: Uuid,
    pub(crate) source: SaleSource,
    pub(crate) ticket_id: Option<Uuid>,
    pub(crate) buyer_id: Option<Uuid>,
    pub(crate) product_id: Uuid,
    pub(crate) quantity: i64,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sale {
    id: Uuid,
    company_id: Uuid,
    draft: SaleDraft,
    sold_on: NaiveDate,
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
    items: Vec<SaleItem>,
    status: CommercialStatus,
    version: i64,
    created_at: DateTime<Utc>,
}

impl Sale {
    pub(crate) fn new(
        company_id: Uuid,
        draft: SaleDraft,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        positive("quantity", draft.quantity)?;
        let items = vec![SaleItem::unpriced(draft.quantity)];
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            sold_on: brasilia::date_of(draft.occurred_at),
            draft,
            price_per_sack: None,
            contract_id: None,
            items,
            status: CommercialStatus::Pending,
            version: 0,
            created_at: now,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        draft: SaleDraft,
        sold_on: NaiveDate,
        price_per_sack: Option<i64>,
        contract_id: Option<Uuid>,
        items: Vec<SaleItem>,
        status: CommercialStatus,
        version: i64,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        positive("quantity", draft.quantity)?;
        Ok(Self {
            id,
            company_id,
            draft,
            sold_on,
            price_per_sack,
            contract_id,
            items,
            status,
            version,
            created_at,
        })
    }

    pub(crate) fn waits_for_board(&self) -> bool {
        self.status == CommercialStatus::Pending
            && self.draft.source == SaleSource::Transfer
            && self.price_per_sack.is_none()
            && self.contract_id.is_none()
    }

    pub(crate) fn price_at_board(
        &mut self,
        board_price_id: Uuid,
        board_price: i64,
        markup: i64,
    ) -> Result<(), DomainError> {
        if !self.waits_for_board() {
            return Err(sale_not_pending());
        }
        self.items = vec![SaleItem::priced(
            self.draft.quantity,
            board_price + markup,
            Some(board_price_id),
        )?];
        self.refresh_status();
        Ok(())
    }

    pub(crate) fn update(
        &mut self,
        buyer_id: Option<Option<Uuid>>,
        price_per_sack: Option<Option<i64>>,
    ) -> Result<(), DomainError> {
        if self.status != CommercialStatus::Pending {
            return Err(sale_not_pending());
        }
        if let Some(buyer_id) = buyer_id {
            self.draft.buyer_id = buyer_id;
        }
        if let Some(price) = price_per_sack {
            let price = price.map(|p| positive("price_per_sack", p)).transpose()?;
            self.items = vec![match price {
                Some(price) => SaleItem::priced(self.draft.quantity, price, None)?,
                None => SaleItem::unpriced(self.draft.quantity),
            }];
            self.price_per_sack = price;
        }
        self.refresh_status();
        Ok(())
    }

    fn refresh_status(&mut self) {
        let priced = self.items.iter().all(|item| item.price_per_sack.is_some());
        if priced && self.draft.buyer_id.is_some() {
            self.status = CommercialStatus::Priced;
        }
    }

    pub(crate) fn cancel(&mut self) -> Result<(), DomainError> {
        if self.status != CommercialStatus::Pending {
            return Err(sale_not_pending());
        }
        self.status = CommercialStatus::Canceled;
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

    pub(crate) fn movement_id(&self) -> Uuid {
        self.draft.movement_id
    }

    pub(crate) fn source(&self) -> SaleSource {
        self.draft.source
    }

    pub(crate) fn ticket_id(&self) -> Option<Uuid> {
        self.draft.ticket_id
    }

    pub(crate) fn buyer_id(&self) -> Option<Uuid> {
        self.draft.buyer_id
    }

    pub(crate) fn product_id(&self) -> Uuid {
        self.draft.product_id
    }

    pub(crate) fn quantity(&self) -> i64 {
        self.draft.quantity
    }

    pub(crate) fn sold_on(&self) -> NaiveDate {
        self.sold_on
    }

    pub(crate) fn occurred_at(&self) -> DateTime<Utc> {
        self.draft.occurred_at
    }

    pub(crate) fn harvest_id(&self) -> Option<Uuid> {
        self.draft.harvest_id
    }

    pub(crate) fn price_per_sack(&self) -> Option<i64> {
        self.price_per_sack
    }

    pub(crate) fn contract_id(&self) -> Option<Uuid> {
        self.contract_id
    }

    pub(crate) fn items(&self) -> &[SaleItem] {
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
    use chrono::TimeZone;

    use super::*;

    pub(crate) fn sale(company_id: Uuid, source: SaleSource, buyer_id: Option<Uuid>) -> Sale {
        Sale::new(
            company_id,
            SaleDraft {
                movement_id: Uuid::now_v7(),
                source,
                ticket_id: None,
                buyer_id,
                product_id: Uuid::now_v7(),
                quantity: 6_000_000,
                occurred_at: Utc.with_ymd_and_hms(2026, 3, 11, 1, 0, 0).unwrap(),
                harvest_id: None,
            },
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn its_date_is_the_movement_date_in_brasilia() {
        let sold = sale(Uuid::now_v7(), SaleSource::Exit, None);
        assert_eq!(
            sold.sold_on(),
            NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()
        );
        assert_eq!(sold.status(), CommercialStatus::Pending);
    }

    #[test]
    fn needs_a_buyer_and_a_price_to_be_priced() {
        let mut sold = sale(Uuid::now_v7(), SaleSource::Exit, None);
        sold.update(None, Some(Some(7_000))).unwrap();
        assert_eq!(sold.status(), CommercialStatus::Pending);
        assert_eq!(sold.value(), Some(700_000));
        sold.update(Some(Some(Uuid::now_v7())), None).unwrap();
        assert_eq!(sold.status(), CommercialStatus::Priced);
        assert!(matches!(
            sold.update(None, Some(None)),
            Err(DomainError::Rule {
                code: "sale_not_pending",
                ..
            })
        ));
        assert!(matches!(
            sold.cancel(),
            Err(DomainError::Rule {
                code: "sale_not_pending",
                ..
            })
        ));
    }

    #[test]
    fn a_sale_to_a_producer_takes_the_lousa_plus_the_markup() {
        let mut sold = sale(Uuid::now_v7(), SaleSource::Transfer, Some(Uuid::now_v7()));
        assert!(sold.waits_for_board());
        let board = Uuid::now_v7();
        sold.price_at_board(board, 5_900, 1_000).unwrap();
        assert_eq!(sold.status(), CommercialStatus::Priced);
        assert_eq!(sold.items()[0].board_price_id, Some(board));
        assert_eq!(sold.value(), Some(690_000));
        assert!(!sold.waits_for_board());
    }

    #[test]
    fn a_pending_sale_is_canceled_and_an_undo_happens_once() {
        let mut sold = sale(Uuid::now_v7(), SaleSource::Exit, None);
        sold.cancel().unwrap();
        assert_eq!(sold.status(), CommercialStatus::Canceled);
        assert!(!sold.undo(false));
        let mut priced = sale(Uuid::now_v7(), SaleSource::Exit, Some(Uuid::now_v7()));
        priced.update(None, Some(Some(100))).unwrap();
        assert!(priced.undo(true));
        assert_eq!(priced.status(), CommercialStatus::Reverted);
    }
}
