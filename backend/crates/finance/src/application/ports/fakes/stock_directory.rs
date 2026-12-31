use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::stock_directory::{ClosedHarvest, GrainBalance, StockDirectory};
use crate::enterprise::value_objects::producer_grain::ProducerGrain;

type BalanceKey = (Uuid, Uuid, Option<Uuid>, Option<Uuid>);

struct Moved {
    company_id: Uuid,
    harvest_id: Uuid,
    recorded_at: DateTime<Utc>,
    ticket_id: Option<Uuid>,
}

#[derive(Default)]
pub struct FakeStockDirectory {
    balances: Mutex<HashMap<BalanceKey, i64>>,
    reversed: Mutex<Vec<(Uuid, Uuid)>>,
    losses_and_adjustments: Mutex<Vec<(Uuid, Uuid)>>,
    moved: Mutex<Vec<Moved>>,
    purchases_moved: Mutex<HashSet<Uuid>>,
}

impl FakeStockDirectory {
    /// The purchase's grain left the producer's balance, which the test sets without it.
    pub fn move_purchase(&self, purchase_id: Uuid) {
        self.purchases_moved.lock().unwrap().insert(purchase_id);
    }

    pub fn record(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
        recorded_at: DateTime<Utc>,
        ticket_id: Option<Uuid>,
    ) {
        self.moved.lock().unwrap().push(Moved {
            company_id,
            harvest_id,
            recorded_at,
            ticket_id,
        });
    }

    pub fn reverse(&self, company_id: Uuid, movement_id: Uuid) {
        self.reversed
            .lock()
            .unwrap()
            .push((company_id, movement_id));
    }

    pub fn lose_or_adjust(&self, company_id: Uuid, movement_id: Uuid) {
        self.losses_and_adjustments
            .lock()
            .unwrap()
            .push((company_id, movement_id));
    }

    pub fn set(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
        self.balances
            .lock()
            .unwrap()
            .insert((company_id, product_id, owner_id, harvest_id), quantity);
    }
}

#[async_trait]
impl StockDirectory for FakeStockDirectory {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError> {
        Ok(self
            .balances
            .lock()
            .unwrap()
            .get(&(company_id, product_id, owner_id, harvest_id))
            .copied()
            .unwrap_or(0))
    }

    async fn left_to_sell(
        &self,
        grain: &ProducerGrain,
        waiting: &[(Uuid, i64)],
    ) -> Result<i64, UseCaseError> {
        let balance = self
            .quantity(
                grain.company_id,
                grain.product_id,
                Some(grain.producer_id),
                grain.harvest_id,
            )
            .await?;
        let moved = self.purchases_moved.lock().unwrap();
        let taken: i64 = waiting
            .iter()
            .filter(|(id, _)| !moved.contains(id))
            .map(|(_, quantity)| quantity)
            .sum();
        Ok(balance - taken)
    }

    async fn grain_balances(
        &self,
        company_id: Uuid,
        harvest_id: Option<Uuid>,
    ) -> Result<Vec<GrainBalance>, UseCaseError> {
        Ok(self
            .balances
            .lock()
            .unwrap()
            .iter()
            .filter(|((company, _, _, harvest), quantity)| {
                *company == company_id
                    && **quantity != 0
                    && harvest_id.is_none_or(|id| *harvest == Some(id))
            })
            .map(
                |(&(_, product_id, owner_id, harvest_id), &quantity)| GrainBalance {
                    product_id,
                    owner_id,
                    harvest_id,
                    quantity,
                },
            )
            .collect())
    }

    async fn negative_grain_balances(
        &self,
        company_id: Uuid,
        owner_ids: &[Uuid],
    ) -> Result<Vec<GrainBalance>, UseCaseError> {
        let mut found: Vec<GrainBalance> = self
            .balances
            .lock()
            .unwrap()
            .iter()
            .filter(|((company, _, owner, _), quantity)| {
                *company == company_id
                    && **quantity < 0
                    && owner.is_some_and(|owner| owner_ids.contains(&owner))
            })
            .map(
                |(&(_, product_id, owner_id, harvest_id), &quantity)| GrainBalance {
                    product_id,
                    owner_id,
                    harvest_id,
                    quantity,
                },
            )
            .collect();
        found.sort_by_key(|balance| (balance.product_id, balance.harvest_id, balance.owner_id));
        Ok(found)
    }

    async fn is_reversed(&self, company_id: Uuid, movement_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self
            .reversed
            .lock()
            .unwrap()
            .contains(&(company_id, movement_id)))
    }

    async fn is_loss_or_adjustment(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(self
            .losses_and_adjustments
            .lock()
            .unwrap()
            .contains(&(company_id, movement_id)))
    }

    async fn harvests_moved_since(
        &self,
        company_id: Uuid,
        closed: &[ClosedHarvest],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let moved = self.moved.lock().unwrap();
        Ok(closed
            .iter()
            .filter(|closed| {
                moved.iter().any(|movement| {
                    movement.company_id == company_id
                        && movement.harvest_id == closed.harvest_id
                        && movement.recorded_at > closed.closed_at
                        && movement
                            .ticket_id
                            .is_none_or(|id| !closed.posted_ticket_ids.contains(&id))
                })
            })
            .map(|closed| closed.harvest_id)
            .collect())
    }
}
