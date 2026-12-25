use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use dashboard::{
    EvaluationSession, Harvest, OpenContracts, Position, Product, ReceivingCapacity, SourceCall,
    StockOwner, ThirdPartyGrain, TitlesTotals, Traded,
};
use inventory::CurrentHarvestSeason;

use shared_kernel::{RepositoryError, UseCaseError, contention};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::dashboard_catalog_options::{crop, harvest, measure};

const CONNECTION_WAIT: Duration = Duration::from_secs(5);
const BEGIN_SNAPSHOT: &str = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";

pub struct DashboardEvaluationSources {
    pool: PgPool,
    connection_wait: Duration,
}

impl DashboardEvaluationSources {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            connection_wait: CONNECTION_WAIT,
        }
    }

    async fn begin(&self, at: DateTime<Utc>) -> Result<Snapshot, UseCaseError> {
        let transaction =
            tokio::time::timeout(self.connection_wait, self.pool.begin_with(BEGIN_SNAPSHOT))
                .await
                .map_err(|_| {
                    RepositoryError::Unexpected("no connection in time for the dashboard".into())
                })?
                .map_err(RepositoryError::from)?;
        Ok(Snapshot { transaction, at })
    }
}

#[async_trait]
impl dashboard::EvaluationSources for DashboardEvaluationSources {
    async fn open(&self, at: DateTime<Utc>) -> Result<Box<dyn EvaluationSession>, UseCaseError> {
        Ok(Box::new(self.begin(at).await?))
    }
}

struct Snapshot {
    transaction: Transaction<'static, Postgres>,
    at: DateTime<Utc>,
}

impl Snapshot {
    async fn start_call(&mut self, time_limit: Duration) -> Result<(), RepositoryError> {
        sqlx::query("SAVEPOINT source_call")
            .execute(&mut *self.transaction)
            .await?;
        sqlx::query("SELECT set_config('statement_timeout', $1, true)")
            .bind(time_limit.as_millis().max(1).to_string())
            .execute(&mut *self.transaction)
            .await?;
        Ok(())
    }

    async fn end_call<T>(&mut self, answer: Result<T, RepositoryError>) -> Result<T, UseCaseError> {
        let end = match answer {
            Ok(_) => "RELEASE SAVEPOINT source_call",
            Err(_) => "ROLLBACK TO SAVEPOINT source_call",
        };
        let ended = sqlx::query(end).execute(&mut *self.transaction).await;
        let answer = answer.map_err(contention)?;
        ended.map_err(RepositoryError::from)?;
        Ok(answer)
    }
}

macro_rules! source_call {
    ($self:ident, $call:ident, $query:path $(, $argument:expr)*) => {{
        let answer = match $self.start_call($call.time_limit).await {
            Ok(()) => {
                $query(&mut *$self.transaction, $call.company_id $(, $argument)*).await
            }
            Err(error) => Err(error),
        };
        $self.end_call(answer).await
    }};
}

#[async_trait]
impl dashboard::FinanceFigures for Snapshot {
    async fn account_balance(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
    ) -> Result<Option<i128>, UseCaseError> {
        let balance = source_call!(self, call, finance::find_account_balance_total, account_id)?;
        Ok(match balance {
            finance::AccountBalance::Total(total) => Some(total.into()),
            finance::AccountBalance::CardHasBills | finance::AccountBalance::NotFound => None,
        })
    }

    async fn titles_totals(
        &mut self,
        call: SourceCall,
        due_until: Option<NaiveDate>,
        today: NaiveDate,
    ) -> Result<TitlesTotals, UseCaseError> {
        let totals = source_call!(self, call, finance::find_title_totals, due_until, today)?;
        Ok(TitlesTotals {
            receivable_open: totals.receivable.open_amount.into(),
            payable_open: totals.payable.open_amount.into(),
            receivable_overdue: totals.receivable.overdue_amount.into(),
            payable_overdue: totals.payable.overdue_amount.into(),
        })
    }

    async fn open_contracts(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, HashMap<Uuid, OpenContracts>>, UseCaseError> {
        let quantities = source_call!(
            self,
            call,
            finance::find_contract_open_quantities,
            harvest_ids
        )?;
        Ok(by_harvest(quantities, product_ids, |open| OpenContracts {
            to_deliver: open.to_deliver.into(),
            to_receive: open.to_receive.into(),
        }))
    }

    async fn unsigned_contracts(&mut self, call: SourceCall) -> Result<i64, UseCaseError> {
        source_call!(self, call, finance::count_unsigned_contracts)
    }

    async fn positions(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, HashMap<Uuid, Position>>, UseCaseError> {
        let totals = source_call!(self, call, finance::find_harvest_trade_totals, harvest_ids)?;
        Ok(by_harvest(totals, product_ids, |trades| Position {
            bought: traded(trades.bought),
            sold: traded(trades.sold),
        }))
    }

    async fn shareholder_ids(&mut self, call: SourceCall) -> Result<HashSet<Uuid>, UseCaseError> {
        source_call!(self, call, finance::find_shareholder_ids)
    }

    async fn receiving_capacity(
        &mut self,
        call: SourceCall,
        third_party_grain: &[ThirdPartyGrain],
    ) -> Result<ReceivingCapacity, UseCaseError> {
        let balances: Vec<finance::ThirdPartyBalance> = third_party_grain
            .iter()
            .map(|balance| finance::ThirdPartyBalance {
                product_id: balance.product_id,
                owner_id: balance.owner_id,
                quantity: balance.quantity,
            })
            .collect();
        let capacity = source_call!(
            self,
            call,
            finance::find_receiving_capacity_totals,
            &balances,
            self.at
        )?;
        Ok(ReceivingCapacity {
            total: capacity.total.map(i128::from),
            per_product: widened(capacity.per_product),
            missing_board_prices: capacity.missing_board_prices,
        })
    }

    async fn board_prices(
        &mut self,
        call: SourceCall,
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        let prices = source_call!(
            self,
            call,
            finance::find_board_prices_in_effect,
            product_ids,
            self.at
        )?;
        Ok(prices
            .into_iter()
            .map(|(product_id, price)| (product_id, price.price_per_sack))
            .collect())
    }
}

#[async_trait]
impl dashboard::StockFigures for Snapshot {
    async fn stock(
        &mut self,
        call: SourceCall,
        harvest_id: Option<Uuid>,
        owner: StockOwner,
        left_out: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i128>, UseCaseError> {
        let owner = match owner {
            StockOwner::Company => inventory::StockOwner::Company,
            StockOwner::ThirdParties => inventory::StockOwner::ThirdParties,
        };
        let sums = source_call!(
            self,
            call,
            inventory::sum_stock_by_product,
            product_ids,
            harvest_id,
            owner,
            left_out
        )?;
        Ok(widened(sums))
    }

    async fn negative_balances(&mut self, call: SourceCall) -> Result<i64, UseCaseError> {
        source_call!(self, call, inventory::count_negative_partner_balances)
    }

    async fn third_party_grain(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<ThirdPartyGrain>, UseCaseError> {
        let balances = source_call!(self, call, inventory::find_third_party_grain)?;
        Ok(balances
            .into_iter()
            .map(|balance| ThirdPartyGrain {
                product_id: balance.product_id,
                owner_id: balance.owner_id,
                quantity: balance.quantity,
            })
            .collect())
    }
}

#[async_trait]
impl dashboard::HarvestCalendar for Snapshot {
    async fn harvests(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<Vec<Harvest>, UseCaseError> {
        let harvests = source_call!(self, call, inventory::find_harvests, ids)?;
        Ok(harvests.into_iter().map(harvest).collect())
    }

    async fn harvests_in_progress(
        &mut self,
        call: SourceCall,
        crop: &str,
        on: NaiveDate,
    ) -> Result<Vec<Harvest>, UseCaseError> {
        let harvests = source_call!(
            self,
            call,
            inventory::find_current_harvests,
            crop,
            on,
            CurrentHarvestSeason::Any
        )?;
        Ok(harvests.into_iter().map(harvest).collect())
    }
}

#[async_trait]
impl dashboard::ProductCatalog for Snapshot {
    async fn products(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<Vec<Product>, UseCaseError> {
        let products = source_call!(self, call, inventory::find_products, ids)?;
        products.into_iter().map(product).collect()
    }

    async fn grain_products(&mut self, call: SourceCall) -> Result<Vec<Product>, UseCaseError> {
        let products = source_call!(self, call, inventory::find_grain_products)?;
        products.into_iter().map(product).collect()
    }
}

fn product(summary: inventory::ProductSummary) -> Result<Product, UseCaseError> {
    Ok(Product {
        measure: measure(&summary)?,
        crop: crop(&summary),
        id: summary.id,
        name: summary.name,
    })
}

fn traded(totals: finance::TradedTotals) -> Traded {
    Traded {
        quantity: totals.quantity,
        priced_quantity: totals.priced_quantity,
        priced_value: totals.priced_value,
    }
}

fn widened(quantities: HashMap<Uuid, i64>) -> HashMap<Uuid, i128> {
    quantities
        .into_iter()
        .map(|(id, quantity)| (id, quantity.into()))
        .collect()
}

fn by_harvest<S, T>(
    figures: HashMap<Uuid, HashMap<Uuid, S>>,
    product_ids: &[Uuid],
    convert: impl Fn(S) -> T,
) -> HashMap<Uuid, HashMap<Uuid, T>> {
    figures
        .into_iter()
        .map(|(harvest_id, products)| {
            let products = products
                .into_iter()
                .filter(|(product_id, _)| product_ids.contains(product_id))
                .map(|(product_id, figure)| (product_id, convert(figure)))
                .collect();
            (harvest_id, products)
        })
        .collect()
}

#[cfg(test)]
mod tests;
