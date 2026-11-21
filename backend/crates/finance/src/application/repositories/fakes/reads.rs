use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate, refused};
use crate::application::repositories::{
    BoardPriceFilter, BoardPriceRepository, CommercialFilter, FreightFilter, FreightRepository,
    InputPurchaseFilter, InputPurchaseRepository, Outcome, PurchaseRepository, Refusal,
    SaleRepository, WithdrawalRepository,
};
use crate::enterprise::entities::{BoardPrice, Freight, InputPurchase, Purchase, Sale, Withdrawal};
use crate::enterprise::value_objects::CommercialStatus;

fn commercial(
    filter: &CommercialFilter,
    partner: Option<Uuid>,
    product: Uuid,
    harvest: Option<Uuid>,
    status: CommercialStatus,
    date: chrono::NaiveDate,
) -> bool {
    filter.partner_id.is_none_or(|id| partner == Some(id))
        && filter.product_id.is_none_or(|id| product == id)
        && filter.harvest_id.is_none_or(|id| harvest == Some(id))
        && filter.status.is_none_or(|s| status == s)
        && filter.from.is_none_or(|d| date >= d)
        && filter.to.is_none_or(|d| date <= d)
}

#[async_trait]
impl BoardPriceRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BoardPrice>, RepositoryError> {
        Ok(self
            .state()
            .board_prices
            .iter()
            .find(|b| b.id() == id && b.company_id() == company_id)
            .cloned())
    }

    async fn in_effect(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Option<BoardPrice>, RepositoryError> {
        Ok(self
            .state()
            .board_prices
            .iter()
            .filter(|b| {
                b.company_id() == company_id
                    && b.product_id() == product_id
                    && b.effective_at() <= at
            })
            .max_by_key(|b| b.effective_at())
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &BoardPriceFilter,
        page: &PageRequest,
    ) -> Result<Page<BoardPrice>, RepositoryError> {
        let state = self.state();
        let mut items: Vec<BoardPrice> = state
            .board_prices
            .iter()
            .filter(|b| b.company_id() == company_id)
            .filter(|b| filter.product_id.is_none_or(|id| b.product_id() == id))
            .filter(|b| filter.from.is_none_or(|at| b.effective_at() >= at))
            .filter(|b| filter.to.is_none_or(|at| b.effective_at() < at))
            .filter(|b| {
                filter.in_effect_at.is_none_or(|at| {
                    b.effective_at() <= at
                        && !state.board_prices.iter().any(|o| {
                            o.company_id() == company_id
                                && o.product_id() == b.product_id()
                                && o.effective_at() > b.effective_at()
                                && o.effective_at() <= at
                        })
                })
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| (b.effective_at(), b.id()).cmp(&(a.effective_at(), a.id())));
        Ok(paginate(items, page))
    }

    async fn remove(
        &self,
        board_price: &BoardPrice,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        let id = Some(board_price.id());
        let used = state.purchases.iter().any(|p| {
            p.spot_price().map(|s| s.board_price_id()) == id
                || p.items().iter().any(|i| i.board_price_id == id)
        }) || state
            .sales
            .iter()
            .any(|s| s.items().iter().any(|i| i.board_price_id == id));
        if used {
            return refused(Refusal::BoardPriceInUse);
        }
        state.board_prices.retain(|b| b.id() != board_price.id());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }
}

#[async_trait]
impl PurchaseRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Purchase>, RepositoryError> {
        Ok(self.purchase(id).filter(|p| p.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Purchase>, RepositoryError> {
        let mut items: Vec<Purchase> = self
            .state()
            .purchases
            .iter()
            .filter(|p| p.company_id() == company_id)
            .filter(|p| {
                commercial(
                    filter,
                    Some(p.producer_id()),
                    p.product_id(),
                    p.harvest_id(),
                    p.status(),
                    p.purchased_on(),
                )
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| (b.purchased_on(), b.id()).cmp(&(a.purchased_on(), a.id())));
        Ok(paginate(items, page))
    }
}

#[async_trait]
impl SaleRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sale>, RepositoryError> {
        Ok(self.sale(id).filter(|s| s.company_id() == company_id))
    }

    async fn find_by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError> {
        Ok(self
            .state()
            .sales
            .iter()
            .find(|s| s.company_id() == company_id && s.movement_id() == movement_id)
            .cloned())
    }

    async fn waiting_for_board(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Sale>, RepositoryError> {
        Ok(self
            .state()
            .sales
            .iter()
            .filter(|s| s.company_id() == company_id && s.product_id() == product_id)
            .filter(|s| s.waits_for_board() && s.occurred_at() >= since)
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Sale>, RepositoryError> {
        let mut items: Vec<Sale> = self
            .state()
            .sales
            .iter()
            .filter(|s| s.company_id() == company_id)
            .filter(|s| {
                commercial(
                    filter,
                    s.buyer_id(),
                    s.product_id(),
                    s.harvest_id(),
                    s.status(),
                    s.sold_on(),
                )
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| (b.sold_on(), b.id()).cmp(&(a.sold_on(), a.id())));
        Ok(paginate(items, page))
    }
}

#[async_trait]
impl WithdrawalRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        Ok(self.withdrawal(id).filter(|w| w.company_id() == company_id))
    }

    async fn find_by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        Ok(self
            .state()
            .withdrawals
            .iter()
            .find(|w| w.company_id() == company_id && w.movement_id() == movement_id)
            .cloned())
    }

    async fn pending(&self, company_id: Uuid) -> Result<Vec<Withdrawal>, RepositoryError> {
        Ok(self
            .state()
            .withdrawals
            .iter()
            .filter(|w| w.company_id() == company_id && w.status() == CommercialStatus::Pending)
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Withdrawal>, RepositoryError> {
        let mut items: Vec<Withdrawal> = self
            .state()
            .withdrawals
            .iter()
            .filter(|w| w.company_id() == company_id)
            .filter(|w| {
                commercial(
                    filter,
                    Some(w.producer_id()),
                    w.product_id(),
                    w.harvest_id(),
                    w.status(),
                    w.withdrawn_on(),
                )
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| (b.withdrawn_on(), b.id()).cmp(&(a.withdrawn_on(), a.id())));
        Ok(paginate(items, page))
    }
}

#[async_trait]
impl InputPurchaseRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<InputPurchase>, RepositoryError> {
        Ok(self
            .input_purchase(id)
            .filter(|p| p.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError> {
        let mut items: Vec<InputPurchase> = self
            .state()
            .input_purchases
            .iter()
            .filter(|p| p.company_id() == company_id)
            .filter(|p| filter.supplier_id.is_none_or(|id| p.supplier_id() == id))
            .filter(|p| {
                filter
                    .product_id
                    .is_none_or(|id| p.items().iter().any(|i| i.product_id() == id))
            })
            .filter(|p| filter.status.is_none_or(|s| p.status() == s))
            .filter(|p| filter.from.is_none_or(|d| p.purchased_on() >= d))
            .filter(|p| filter.to.is_none_or(|d| p.purchased_on() <= d))
            .cloned()
            .collect();
        items.sort_by(|a, b| (b.purchased_on(), b.id()).cmp(&(a.purchased_on(), a.id())));
        Ok(paginate(items, page))
    }
}

#[async_trait]
impl FreightRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Freight>, RepositoryError> {
        Ok(self
            .state()
            .freights
            .iter()
            .find(|f| f.id() == id && f.company_id() == company_id && f.deleted_at().is_none())
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &FreightFilter,
        page: &PageRequest,
    ) -> Result<Page<Freight>, RepositoryError> {
        let mut items: Vec<Freight> = self
            .state()
            .freights
            .iter()
            .filter(|f| f.company_id() == company_id && f.deleted_at().is_none())
            .filter(|f| filter.ticket_id.is_none_or(|id| f.ticket_id() == Some(id)))
            .filter(|f| filter.carrier_id.is_none_or(|id| f.carrier_id() == id))
            .filter(|f| filter.company_pays.is_none_or(|p| f.company_pays() == p))
            .filter(|f| filter.from.is_none_or(|at| f.created_at() >= at))
            .filter(|f| filter.to.is_none_or(|at| f.created_at() < at))
            .cloned()
            .collect();
        items.sort_by(|a, b| (b.created_at(), b.id()).cmp(&(a.created_at(), a.id())));
        Ok(paginate(items, page))
    }
}
