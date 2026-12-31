use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use dashboard::{
    AccountBalance, AccountMonth, AccountMonths, AccountProblem, CategoryAmount, CategoryKind,
    CategoryMonths, CategoryOpen, EvaluationSession, GrainStock, Harvest, InterestAndDiscounts,
    MonthAmount, MonthWindow, OpenByDue, OpenContracts, OpenSchedule, OpenSide, PartnerAmount,
    PlantingCost, PlantingYield, Position, Product, ReceivingCapacity, SourceCall, StockOwner,
    ThirdPartyGrain, TitlesTotals, Traded, TradesOfMonth, WeighedMonth, WithdrawnMonth,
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
        let mut transaction =
            tokio::time::timeout(self.connection_wait, self.pool.begin_with(BEGIN_SNAPSHOT))
                .await
                .map_err(|_| {
                    RepositoryError::Unexpected("no connection in time for the dashboard".into())
                })?
                .map_err(RepositoryError::from)?;
        sqlx::query("SET LOCAL jit = off")
            .execute(&mut *transaction)
            .await
            .map_err(RepositoryError::from)?;
        Ok(Snapshot {
            transaction,
            at,
            accounts_balance: None,
        })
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
    accounts_balance: Option<(Uuid, i64)>,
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

fn account_problem(problem: finance::AccountProblem) -> AccountProblem {
    match problem {
        finance::AccountProblem::NotFound => AccountProblem::NotFound,
        finance::AccountProblem::CardHasBills => AccountProblem::CardHasBills,
    }
}

#[async_trait]
impl dashboard::FinanceFigures for Snapshot {
    async fn account_balance(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
    ) -> Result<Result<i128, AccountProblem>, UseCaseError> {
        let balance = source_call!(self, call, finance::find_account_balance_total, account_id)?;
        if account_id.is_none() {
            self.accounts_balance = balance.ok().map(|balance| (call.company_id, balance));
        }
        Ok(balance.map(i128::from).map_err(account_problem))
    }

    async fn cards_owed(&mut self, call: SourceCall) -> Result<i128, UseCaseError> {
        Ok(source_call!(self, call, finance::find_cards_owed_total)?.into())
    }

    async fn interest_and_discounts(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
        with_payroll: bool,
    ) -> Result<InterestAndDiscounts, UseCaseError> {
        let totals = source_call!(
            self,
            call,
            finance::find_interest_and_discounts,
            window.from,
            window.until,
            with_payroll
        )?;
        Ok(InterestAndDiscounts {
            interest_paid: totals.interest_paid.into(),
            interest_received: totals.interest_received.into(),
            discount_obtained: totals.discount_obtained.into(),
            discount_given: totals.discount_given.into(),
        })
    }

    async fn has_credit_card(&mut self, call: SourceCall) -> Result<bool, UseCaseError> {
        source_call!(self, call, finance::has_credit_card)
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
            to_deliver_by_value: open.to_deliver_by_value.contracts > 0,
            to_receive_by_value: open.to_receive_by_value.contracts > 0,
        }))
    }

    async fn unsigned_contracts(&mut self, call: SourceCall) -> Result<i64, UseCaseError> {
        source_call!(self, call, finance::count_unsigned_contracts)
    }

    async fn closed_harvests(&mut self, call: SourceCall) -> Result<Vec<Uuid>, UseCaseError> {
        source_call!(self, call, finance::find_closed_harvest_ids)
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
        let accounts_balance = self
            .accounts_balance
            .filter(|(company_id, _)| *company_id == call.company_id)
            .map(|(_, balance)| balance);
        let capacity = source_call!(
            self,
            call,
            finance::find_receiving_capacity_totals,
            accounts_balance,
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

    async fn account_months(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Result<AccountMonths, AccountProblem>, UseCaseError> {
        let found = source_call!(
            self,
            call,
            finance::find_account_months,
            account_id,
            window.from,
            window.until
        )?;
        Ok(found.map_err(account_problem).map(|found| AccountMonths {
            months: found
                .months
                .into_iter()
                .map(|month| AccountMonth {
                    month: month.month,
                    money_in: month.money_in.into(),
                    money_out: month.money_out.into(),
                    balance: month.balance.map(i128::from),
                })
                .collect(),
            dated_ahead: found.dated_ahead,
        }))
    }

    async fn account_balances(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<AccountBalance>, UseCaseError> {
        let balances = source_call!(self, call, finance::find_account_balances)?;
        Ok(balances
            .into_iter()
            .map(|account| AccountBalance {
                id: account.id,
                name: account.name,
                balance: account.balance.into(),
            })
            .collect())
    }

    async fn open_by_due(
        &mut self,
        call: SourceCall,
        today: NaiveDate,
        until: NaiveDate,
    ) -> Result<OpenByDue, UseCaseError> {
        let open = source_call!(self, call, finance::find_open_by_due, today, until)?;
        Ok(OpenByDue {
            receivable: open_schedule(open.receivable),
            payable: open_schedule(open.payable),
        })
    }

    async fn categories_by_month(
        &mut self,
        call: SourceCall,
        kind: CategoryKind,
        window: MonthWindow,
    ) -> Result<Vec<CategoryMonths>, UseCaseError> {
        let kind = match kind {
            CategoryKind::Income => finance::CategoryKind::Income,
            CategoryKind::Expense => finance::CategoryKind::Expense,
        };
        let categories = source_call!(
            self,
            call,
            finance::find_categories_by_month,
            kind,
            window.from,
            window.until
        )?;
        Ok(categories.into_iter().map(category_months).collect())
    }

    async fn category_by_month(
        &mut self,
        call: SourceCall,
        category_id: Uuid,
        window: MonthWindow,
    ) -> Result<Option<CategoryMonths>, UseCaseError> {
        let category = source_call!(
            self,
            call,
            finance::find_category_by_month,
            category_id,
            window.from,
            window.until
        )?;
        Ok(category.map(category_months))
    }

    async fn paid_by_partner(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        let paid = source_call!(
            self,
            call,
            finance::find_paid_by_partner,
            window.from,
            window.until
        )?;
        Ok(paid.into_iter().map(partner_amount).collect())
    }

    async fn open_by_partner(
        &mut self,
        call: SourceCall,
        side: OpenSide,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        let kind = match side {
            OpenSide::ToReceive => finance::TitleKind::Receivable,
            OpenSide::ToPay => finance::TitleKind::Payable,
        };
        let open = source_call!(self, call, finance::find_open_by_partner, kind)?;
        Ok(open.into_iter().map(partner_amount).collect())
    }

    async fn payable_by_category(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<CategoryOpen>, UseCaseError> {
        let open = source_call!(self, call, finance::find_payable_by_category)?;
        Ok(open
            .into_iter()
            .map(|category| CategoryOpen {
                id: category.id,
                name: category.name,
                amount: category.amount.into(),
            })
            .collect())
    }

    async fn withdrawn_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<WithdrawnMonth>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            finance::find_withdrawn_by_month,
            product_id,
            harvest_id,
            window.from,
            window.until
        )?;
        Ok(read
            .into_iter()
            .map(|(month, undone_movement, quantity)| WithdrawnMonth {
                month,
                undone_movement,
                quantity: quantity.into(),
            })
            .collect())
    }

    async fn planting_expenses(
        &mut self,
        call: SourceCall,
        planting_ids: &[Uuid],
        with_payroll: bool,
    ) -> Result<HashMap<Uuid, i128>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            finance::find_totals_of_plantings,
            planting_ids,
            with_payroll
        )?;
        Ok(read
            .into_iter()
            .map(|(id, amount)| (id, amount.into()))
            .collect())
    }

    async fn bought_by_producer(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            finance::find_bought_by_producer,
            product_id,
            window.from,
            window.until
        )?;
        Ok(read.into_iter().map(partner_amount).collect())
    }

    async fn sold_by_buyer(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            finance::find_sold_by_buyer,
            product_id,
            window.from,
            window.until
        )?;
        Ok(read.into_iter().map(partner_amount).collect())
    }

    async fn input_purchases_by_month(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            finance::find_input_purchases_by_month,
            window.from,
            window.until
        )?;
        Ok(read.into_iter().map(month_amount).collect())
    }

    async fn trades_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<TradesOfMonth>, UseCaseError> {
        let months = source_call!(
            self,
            call,
            finance::find_trades_by_month,
            product_id,
            harvest_id,
            window.from,
            window.until
        )?;
        Ok(months
            .into_iter()
            .map(|(month, totals)| TradesOfMonth {
                month,
                trades: Position {
                    bought: traded(totals.bought),
                    sold: traded(totals.sold),
                },
            })
            .collect())
    }

    async fn board_prices_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        ends: &[DateTime<Utc>],
    ) -> Result<Vec<Option<i64>>, UseCaseError> {
        source_call!(
            self,
            call,
            finance::find_board_prices_by_month,
            product_id,
            ends,
            self.at
        )
    }
}

#[async_trait]
impl dashboard::PartnerNames for Snapshot {
    async fn partner_names(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let partners = source_call!(self, call, party::find_partners, ids)?;
        Ok(partners
            .into_iter()
            .map(|partner| (partner.id, partner.name))
            .collect())
    }
}

fn month_amount((month, amount): (NaiveDate, i64)) -> MonthAmount {
    MonthAmount {
        month,
        amount: amount.into(),
    }
}

#[async_trait]
impl dashboard::FieldFigures for Snapshot {
    async fn harvested_by_month(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            farming::find_harvested_by_month,
            harvest_ids,
            window.from,
            window.until
        )?;
        Ok(read.into_iter().map(month_amount).collect())
    }

    async fn planting_yields(
        &mut self,
        call: SourceCall,
        harvest_id: Uuid,
    ) -> Result<Vec<PlantingYield>, UseCaseError> {
        let read = source_call!(self, call, farming::find_planting_yields, harvest_id)?;
        Ok(read
            .into_iter()
            .map(|planting| PlantingYield {
                planting_id: planting.planting_id,
                field_name: planting.field_name,
                property_name: planting.property_name,
                planted_area_m2: planting.planted_area_m2,
                final_grams: planting.final_grams.into(),
            })
            .collect())
    }

    async fn planting_costs(
        &mut self,
        call: SourceCall,
        harvest_id: Uuid,
    ) -> Result<Vec<PlantingCost>, UseCaseError> {
        let read = source_call!(self, call, farming::find_planting_costs, harvest_id)?;
        Ok(read
            .into_iter()
            .map(|planting| PlantingCost {
                planting_id: planting.planting_id,
                field_name: planting.field_name,
                property_name: planting.property_name,
                planted_area_m2: planting.planted_area_m2,
                applications: planting.applications.into(),
            })
            .collect())
    }
}

#[async_trait]
impl dashboard::WeighingFigures for Snapshot {
    async fn weighed_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<WeighedMonth>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            weighing::find_weighed_by_month,
            product_id,
            window.from,
            window.until
        )?;
        Ok(read
            .into_iter()
            .map(|month| WeighedMonth {
                month: month.month,
                inbound: month.inbound_grams.into(),
                outbound: month.outbound_grams.into(),
            })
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

    async fn negative_balances(
        &mut self,
        call: SourceCall,
        closed_harvest_ids: &[Uuid],
    ) -> Result<i64, UseCaseError> {
        source_call!(
            self,
            call,
            inventory::count_negative_partner_balances,
            closed_harvest_ids
        )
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

    async fn own_stock_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
    ) -> Result<Vec<i128>, UseCaseError> {
        let stock = source_call!(
            self,
            call,
            inventory::find_own_stock_by_month,
            product_id,
            harvest_id,
            ends
        )?;
        Ok(stock.into_iter().map(i128::from).collect())
    }

    async fn third_party_stock_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
        left_out: &[Uuid],
    ) -> Result<Vec<i128>, UseCaseError> {
        let stock = source_call!(
            self,
            call,
            inventory::find_third_party_stock_by_month,
            product_id,
            harvest_id,
            ends,
            left_out
        )?;
        Ok(stock.into_iter().map(i128::from).collect())
    }

    async fn reversed_movements(
        &mut self,
        call: SourceCall,
        movement_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let read = source_call!(self, call, inventory::find_reversed_movements, movement_ids)?;
        Ok(read.into_iter().collect())
    }

    async fn losses_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError> {
        let read = source_call!(
            self,
            call,
            inventory::find_losses_by_month,
            product_id,
            harvest_id,
            window.from,
            window.until
        )?;
        Ok(read.into_iter().map(month_amount).collect())
    }

    async fn grain_stock(&mut self, call: SourceCall) -> Result<Vec<GrainStock>, UseCaseError> {
        let stock = source_call!(self, call, inventory::find_grain_stock)?;
        Ok(stock
            .into_iter()
            .map(|stock| GrainStock {
                product_id: stock.product_id,
                product: stock.product,
                harvest: stock.harvest,
                quantity: stock.quantity.into(),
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

    async fn harvests_of_crop(
        &mut self,
        call: SourceCall,
        crop: &str,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        source_call!(self, call, inventory::find_harvest_ids_of_crop, crop)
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

fn open_schedule(schedule: finance::OpenSchedule) -> OpenSchedule {
    OpenSchedule {
        overdue_to_30_days: schedule.overdue_to_30_days.into(),
        overdue_31_to_60_days: schedule.overdue_31_to_60_days.into(),
        overdue_61_to_90_days: schedule.overdue_61_to_90_days.into(),
        overdue_over_90_days: schedule.overdue_over_90_days.into(),
        by_month: schedule
            .by_month
            .into_iter()
            .map(|(month, amount)| (month, amount.into()))
            .collect(),
        later: schedule.later.into(),
    }
}

fn category_months(category: finance::CategoryMonths) -> CategoryMonths {
    CategoryMonths {
        id: category.id,
        name: category.name,
        is_payroll: category.is_payroll,
        outside: category.outside,
        amounts: category
            .amounts
            .into_iter()
            .map(|amount| CategoryAmount {
                month: amount.month,
                payroll: amount.payroll,
                amount: amount.amount.into(),
                encontro: amount.encontro.into(),
            })
            .collect(),
    }
}

fn partner_amount(partner: finance::PartnerAmount) -> PartnerAmount {
    PartnerAmount {
        partner_id: partner.partner_id,
        amount: partner.amount.into(),
        encontro: partner.encontro.into(),
    }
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
