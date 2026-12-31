use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use super::catalog_options::{AccountOption, CatalogOptions, CategoryOption, ProductOption};
use super::evaluation_sources::{EvaluationSession, EvaluationSources, SourceCall};
use super::field_figures::{FieldFigures, PlantingCost, PlantingYield};
use super::finance_figures::{
    AccountBalance, AccountMonths, AccountProblem, ByHarvest, CategoryKind, CategoryMonths,
    CategoryOpen, FinanceFigures, InterestAndDiscounts, MonthAmount, OpenByDue, OpenContracts,
    OpenSide, PartnerAmount, Position, ReceivingCapacity, TitlesTotals, TradesOfMonth,
    WithdrawnMonth,
};
use super::harvest_calendar::{Harvest, HarvestCalendar};
use super::partner_names::PartnerNames;
use super::product_catalog::{Product, ProductCatalog};
use super::stock_figures::{GrainStock, StockFigures, ThirdPartyGrain};
use super::weighing_figures::{WeighedMonth, WeighingFigures};
use crate::enterprise::value_objects::formula::StockOwner;
use crate::enterprise::value_objects::month_window::MonthWindow;

pub struct OpenTitle {
    pub receivable: bool,
    pub due_on: NaiveDate,
    pub amount: i128,
}

pub struct PartnerStock {
    pub harvest_id: Option<Uuid>,
    pub product_id: Uuid,
    pub owner_id: Uuid,
    pub quantity: i128,
}

#[derive(Default)]
pub struct Figures {
    pub company_id: Uuid,
    pub accounts: HashMap<Uuid, i128>,
    pub cards_with_bills: HashSet<Uuid>,
    pub cards_owed: i128,
    pub interest_and_discounts: HashMap<(MonthWindow, bool), InterestAndDiscounts>,
    pub neighbour: Option<Box<Figures>>,
    pub titles: Vec<OpenTitle>,
    pub account_months: Option<AccountMonths>,
    pub account_balances: Vec<AccountBalance>,
    pub open_by_due: OpenByDue,
    pub categories: Vec<(CategoryKind, CategoryMonths)>,
    pub category_options: Vec<CategoryOption>,
    pub paid_by_partner: Vec<PartnerAmount>,
    pub open_by_partner: Vec<(OpenSide, PartnerAmount)>,
    pub payable_by_category: Vec<CategoryOpen>,
    pub partner_names: HashMap<Uuid, String>,
    pub names_asked: Vec<Uuid>,
    pub trades: Vec<TradesOfMonth>,
    pub board_months: Vec<Option<i64>>,
    pub stock_months: Vec<i128>,
    pub grain_stock: Vec<GrainStock>,
    pub bought_by_producer: Vec<PartnerAmount>,
    pub sold_by_buyer: Vec<PartnerAmount>,
    pub input_purchases: Vec<MonthAmount>,
    pub losses: Vec<MonthAmount>,
    pub weighed: Vec<WeighedMonth>,
    pub harvested: Vec<MonthAmount>,
    pub harvests_asked: Vec<Vec<Uuid>>,
    pub planting_costs: Vec<PlantingCost>,
    pub planting_yields: Vec<PlantingYield>,
    pub withdrawn: Vec<WithdrawnMonth>,
    pub reversed_movements: HashSet<Uuid>,
    pub movements_asked: Vec<Vec<Uuid>>,
    pub planting_expenses: HashMap<Uuid, i128>,
    pub planting_payroll: HashMap<Uuid, i128>,
    pub grain_asked: Vec<(Uuid, Option<Uuid>)>,
    pub owners_left_out: Vec<Uuid>,
    pub ends: Vec<DateTime<Utc>>,
    pub windows: Vec<MonthWindow>,
    pub contracts: HashMap<(Uuid, Uuid), OpenContracts>,
    pub unsigned: i64,
    pub positions: HashMap<(Uuid, Uuid), Position>,
    pub capacity: ReceivingCapacity,
    pub board_prices: HashMap<Uuid, i64>,
    pub stock: HashMap<(Option<Uuid>, StockOwner, Uuid), i128>,
    pub partner_stock: Vec<PartnerStock>,
    pub shareholders: HashSet<Uuid>,
    pub negative: i64,
    pub closed_harvests: Vec<Uuid>,
    pub harvests_left_out: Vec<Uuid>,
    pub products: Vec<Product>,
    pub harvests: Vec<Harvest>,
    pub failing: HashSet<&'static str>,
    pub slow: HashMap<&'static str, Duration>,
    pub calls: Vec<&'static str>,
    pub limits: Vec<Duration>,
    pub opened: usize,
    pub opened_at: Option<DateTime<Utc>>,
}

impl Figures {
    fn account(&self, id: Uuid) -> Result<i128, AccountProblem> {
        if self.cards_with_bills.contains(&id) {
            return Err(AccountProblem::CardHasBills);
        }
        self.accounts
            .get(&id)
            .copied()
            .ok_or(AccountProblem::NotFound)
    }
}

#[derive(Clone, Default)]
pub struct FakeSources(Arc<Mutex<Figures>>);

impl FakeSources {
    pub fn change(&self, change: impl FnOnce(&mut Figures)) {
        change(&mut self.0.lock().unwrap());
    }

    pub fn read<T>(&self, read: impl FnOnce(&Figures) -> T) -> T {
        read(&self.0.lock().unwrap())
    }

    pub fn calls(&self) -> Vec<&'static str> {
        self.read(|figures| figures.calls.clone())
    }

    async fn answer<T: Default>(
        &self,
        source: &'static str,
        call: SourceCall,
        answer: impl FnOnce(&Figures) -> T,
    ) -> Result<T, UseCaseError> {
        let slow = {
            let mut figures = self.0.lock().unwrap();
            figures.calls.push(source);
            figures.limits.push(call.time_limit);
            figures.slow.get(source).copied()
        };
        if let Some(slow) = slow {
            tokio::time::sleep(slow.min(call.time_limit)).await;
            if slow > call.time_limit {
                return Err(RepositoryError::Conflict("contention".to_string()).into());
            }
        }
        self.read(|figures| {
            if figures.failing.contains(source) {
                return Err(RepositoryError::Unexpected("the source failed".into()).into());
            }
            Ok([Some(figures), figures.neighbour.as_deref()]
                .into_iter()
                .flatten()
                .find(|figures| figures.company_id == call.company_id)
                .map(answer)
                .unwrap_or_default())
        })
    }
}

#[async_trait]
impl EvaluationSources for FakeSources {
    async fn open(&self, at: DateTime<Utc>) -> Result<Box<dyn EvaluationSession>, UseCaseError> {
        self.change(|figures| {
            figures.opened += 1;
            figures.opened_at = Some(at);
        });
        Ok(Box::new(self.clone()))
    }
}

#[async_trait]
impl FinanceFigures for FakeSources {
    async fn account_balance(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
    ) -> Result<Result<i128, AccountProblem>, UseCaseError> {
        self.answer("account_balance", call, |figures| {
            Some(match account_id {
                Some(id) => figures.account(id),
                None => Ok(figures.accounts.values().sum()),
            })
        })
        .await
        .map(|found| found.unwrap_or(Err(AccountProblem::NotFound)))
    }

    async fn cards_owed(&mut self, call: SourceCall) -> Result<i128, UseCaseError> {
        self.answer("cards_owed", call, |figures| figures.cards_owed)
            .await
    }

    async fn interest_and_discounts(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
        with_payroll: bool,
    ) -> Result<InterestAndDiscounts, UseCaseError> {
        self.answer("interest_and_discounts", call, |figures| {
            figures
                .interest_and_discounts
                .get(&(window, with_payroll))
                .copied()
                .unwrap_or_default()
        })
        .await
    }

    async fn has_credit_card(&mut self, call: SourceCall) -> Result<bool, UseCaseError> {
        self.answer("has_credit_card", call, |figures| {
            !figures.cards_with_bills.is_empty()
        })
        .await
    }

    async fn titles_totals(
        &mut self,
        call: SourceCall,
        due_until: Option<NaiveDate>,
        today: NaiveDate,
    ) -> Result<TitlesTotals, UseCaseError> {
        self.answer("titles_totals", call, |figures| {
            let sum = |receivable: bool, counts: &dyn Fn(NaiveDate) -> bool| {
                figures
                    .titles
                    .iter()
                    .filter(|title| title.receivable == receivable && counts(title.due_on))
                    .map(|title| title.amount)
                    .sum()
            };
            let open = |due_on| due_until.is_none_or(|until| due_on <= until);
            let overdue = |due_on| due_on < today;
            TitlesTotals {
                receivable_open: sum(true, &open),
                payable_open: sum(false, &open),
                receivable_overdue: sum(true, &overdue),
                payable_overdue: sum(false, &overdue),
            }
        })
        .await
    }

    async fn open_contracts(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<ByHarvest<OpenContracts>, UseCaseError> {
        self.answer("open_contracts", call, |figures| {
            by_harvest(harvest_ids, product_ids, &figures.contracts)
        })
        .await
    }

    async fn unsigned_contracts(&mut self, call: SourceCall) -> Result<i64, UseCaseError> {
        self.answer("unsigned_contracts", call, |figures| figures.unsigned)
            .await
    }

    async fn closed_harvests(&mut self, call: SourceCall) -> Result<Vec<Uuid>, UseCaseError> {
        self.answer("closed_harvests", call, |figures| {
            figures.closed_harvests.clone()
        })
        .await
    }

    async fn positions(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<ByHarvest<Position>, UseCaseError> {
        self.answer("positions", call, |figures| {
            by_harvest(harvest_ids, product_ids, &figures.positions)
        })
        .await
    }

    async fn shareholder_ids(&mut self, call: SourceCall) -> Result<HashSet<Uuid>, UseCaseError> {
        self.answer("shareholder_ids", call, |figures| {
            figures.shareholders.clone()
        })
        .await
    }

    async fn receiving_capacity(
        &mut self,
        call: SourceCall,
        _third_party_grain: &[ThirdPartyGrain],
    ) -> Result<ReceivingCapacity, UseCaseError> {
        self.answer("receiving_capacity", call, |figures| {
            figures.capacity.clone()
        })
        .await
    }

    async fn board_prices(
        &mut self,
        call: SourceCall,
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        self.answer("board_prices", call, |figures| {
            by_product(product_ids, |id| figures.board_prices.get(&id))
        })
        .await
    }

    async fn account_months(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Result<AccountMonths, AccountProblem>, UseCaseError> {
        self.change(|figures| figures.windows.push(window));
        self.answer("account_months", call, |figures| {
            Some(match account_id.map(|id| figures.account(id)) {
                Some(Err(problem)) => Err(problem),
                _ => figures
                    .account_months
                    .clone()
                    .ok_or(AccountProblem::NotFound),
            })
        })
        .await
        .map(|found| found.unwrap_or(Err(AccountProblem::NotFound)))
    }

    async fn account_balances(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<AccountBalance>, UseCaseError> {
        self.answer("account_balances", call, |figures| {
            figures.account_balances.clone()
        })
        .await
    }

    async fn open_by_due(
        &mut self,
        call: SourceCall,
        today: NaiveDate,
        until: NaiveDate,
    ) -> Result<OpenByDue, UseCaseError> {
        self.change(|figures| figures.windows.push(MonthWindow { from: today, until }));
        self.answer("open_by_due", call, |figures| figures.open_by_due.clone())
            .await
    }

    async fn categories_by_month(
        &mut self,
        call: SourceCall,
        kind: CategoryKind,
        window: MonthWindow,
    ) -> Result<Vec<CategoryMonths>, UseCaseError> {
        self.change(|figures| figures.windows.push(window));
        self.answer("categories_by_month", call, |figures| {
            figures
                .categories
                .iter()
                .filter(|(of, _)| *of == kind)
                .map(|(_, category)| category.clone())
                .collect()
        })
        .await
    }

    async fn category_by_month(
        &mut self,
        call: SourceCall,
        category_id: Uuid,
        window: MonthWindow,
    ) -> Result<Option<CategoryMonths>, UseCaseError> {
        self.change(|figures| figures.windows.push(window));
        self.answer("category_by_month", call, |figures| {
            figures
                .categories
                .iter()
                .find(|(_, category)| category.id == category_id)
                .map(|(_, category)| category.clone())
        })
        .await
    }

    async fn paid_by_partner(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        self.change(|figures| figures.windows.push(window));
        self.answer("paid_by_partner", call, |figures| {
            figures.paid_by_partner.clone()
        })
        .await
    }

    async fn open_by_partner(
        &mut self,
        call: SourceCall,
        side: OpenSide,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        self.answer("open_by_partner", call, |figures| {
            figures
                .open_by_partner
                .iter()
                .filter(|(of, _)| *of == side)
                .map(|(_, partner)| *partner)
                .collect()
        })
        .await
    }

    async fn payable_by_category(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<CategoryOpen>, UseCaseError> {
        self.answer("payable_by_category", call, |figures| {
            figures.payable_by_category.clone()
        })
        .await
    }

    async fn withdrawn_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<WithdrawnMonth>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
            figures.grain_asked.push((product_id, harvest_id));
        });
        self.answer("withdrawn_by_month", call, |figures| {
            figures.withdrawn.clone()
        })
        .await
    }

    async fn planting_expenses(
        &mut self,
        call: SourceCall,
        planting_ids: &[Uuid],
        with_payroll: bool,
    ) -> Result<HashMap<Uuid, i128>, UseCaseError> {
        self.answer("planting_expenses", call, |figures| {
            let payroll = figures.planting_payroll.iter().filter(|_| with_payroll);
            let mut totals: HashMap<Uuid, i128> = HashMap::new();
            for (id, amount) in figures.planting_expenses.iter().chain(payroll) {
                if planting_ids.contains(id) {
                    *totals.entry(*id).or_default() += *amount;
                }
            }
            totals
        })
        .await
    }

    async fn bought_by_producer(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
            figures.grain_asked.push((product_id, None));
        });
        self.answer("bought_by_producer", call, |figures| {
            figures.bought_by_producer.clone()
        })
        .await
    }

    async fn sold_by_buyer(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
            figures.grain_asked.push((product_id, None));
        });
        self.answer("sold_by_buyer", call, |figures| {
            figures.sold_by_buyer.clone()
        })
        .await
    }

    async fn input_purchases_by_month(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
        });
        self.answer("input_purchases_by_month", call, |figures| {
            figures.input_purchases.clone()
        })
        .await
    }

    async fn trades_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<TradesOfMonth>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
            figures.grain_asked.push((product_id, harvest_id));
        });
        self.answer("trades_by_month", call, |figures| figures.trades.clone())
            .await
    }

    async fn board_prices_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        ends: &[DateTime<Utc>],
    ) -> Result<Vec<Option<i64>>, UseCaseError> {
        self.change(|figures| {
            figures.ends = ends.to_vec();
            figures.grain_asked.push((product_id, None));
        });
        self.answer("board_prices_by_month", call, |figures| {
            figures.board_months.clone()
        })
        .await
    }
}

#[async_trait]
impl PartnerNames for FakeSources {
    async fn partner_names(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.change(|figures| figures.names_asked = ids.to_vec());
        self.answer("partner_names", call, |figures| {
            figures
                .partner_names
                .iter()
                .filter(|(id, _)| ids.contains(id))
                .map(|(id, name)| (*id, name.clone()))
                .collect()
        })
        .await
    }
}

#[async_trait]
impl FieldFigures for FakeSources {
    async fn harvested_by_month(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
            figures.harvests_asked.push(harvest_ids.to_vec());
        });
        self.answer("harvested_by_month", call, |figures| {
            figures.harvested.clone()
        })
        .await
    }

    async fn planting_yields(
        &mut self,
        call: SourceCall,
        harvest_id: Uuid,
    ) -> Result<Vec<PlantingYield>, UseCaseError> {
        self.change(|figures| figures.harvests_asked.push(vec![harvest_id]));
        self.answer("planting_yields", call, |figures| {
            figures.planting_yields.clone()
        })
        .await
    }

    async fn planting_costs(
        &mut self,
        call: SourceCall,
        harvest_id: Uuid,
    ) -> Result<Vec<PlantingCost>, UseCaseError> {
        self.change(|figures| figures.harvests_asked.push(vec![harvest_id]));
        self.answer("planting_costs", call, |figures| {
            figures.planting_costs.clone()
        })
        .await
    }
}

#[async_trait]
impl WeighingFigures for FakeSources {
    async fn weighed_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<WeighedMonth>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
            figures.grain_asked.push((product_id, None));
        });
        self.answer("weighed_by_month", call, |figures| figures.weighed.clone())
            .await
    }
}

#[async_trait]
impl StockFigures for FakeSources {
    async fn stock(
        &mut self,
        call: SourceCall,
        harvest_id: Option<Uuid>,
        owner: StockOwner,
        left_out: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i128>, UseCaseError> {
        self.answer("stock", call, |figures| {
            let mut stock = by_product(product_ids, |id| {
                figures.stock.get(&(harvest_id, owner, id))
            });
            for partner in figures.partner_stock.iter().filter(|partner| {
                owner == StockOwner::ThirdParties
                    && partner.harvest_id == harvest_id
                    && product_ids.contains(&partner.product_id)
                    && !left_out.contains(&partner.owner_id)
            }) {
                *stock.entry(partner.product_id).or_default() += partner.quantity;
            }
            stock
        })
        .await
    }

    async fn negative_balances(
        &mut self,
        call: SourceCall,
        closed_harvest_ids: &[Uuid],
    ) -> Result<i64, UseCaseError> {
        self.change(|figures| figures.harvests_left_out = closed_harvest_ids.to_vec());
        self.answer("negative_balances", call, |figures| figures.negative)
            .await
    }

    async fn third_party_grain(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<ThirdPartyGrain>, UseCaseError> {
        self.answer("third_party_grain", call, |_| Vec::new()).await
    }

    async fn own_stock_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
    ) -> Result<Vec<i128>, UseCaseError> {
        self.change(|figures| {
            figures.ends = ends.to_vec();
            figures.grain_asked.push((product_id, harvest_id));
        });
        self.answer("own_stock_by_month", call, |figures| {
            figures.stock_months.clone()
        })
        .await
    }

    async fn third_party_stock_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
        left_out: &[Uuid],
    ) -> Result<Vec<i128>, UseCaseError> {
        self.change(|figures| {
            figures.ends = ends.to_vec();
            figures.grain_asked.push((product_id, harvest_id));
            figures.owners_left_out = left_out.to_vec();
        });
        self.answer("third_party_stock_by_month", call, |figures| {
            figures.stock_months.clone()
        })
        .await
    }

    async fn reversed_movements(
        &mut self,
        call: SourceCall,
        movement_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        self.change(|figures| figures.movements_asked.push(movement_ids.to_vec()));
        self.answer("reversed_movements", call, |figures| {
            figures.reversed_movements.clone()
        })
        .await
    }

    async fn losses_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError> {
        self.change(|figures| {
            figures.windows.push(window);
            figures.grain_asked.push((product_id, harvest_id));
        });
        self.answer("losses_by_month", call, |figures| figures.losses.clone())
            .await
    }

    async fn grain_stock(&mut self, call: SourceCall) -> Result<Vec<GrainStock>, UseCaseError> {
        self.answer("grain_stock", call, |figures| figures.grain_stock.clone())
            .await
    }
}

#[async_trait]
impl HarvestCalendar for FakeSources {
    async fn harvests(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<Vec<Harvest>, UseCaseError> {
        self.answer("harvests", call, |figures| {
            figures
                .harvests
                .iter()
                .filter(|harvest| ids.contains(&harvest.id))
                .cloned()
                .collect()
        })
        .await
    }

    async fn harvests_of_crop(
        &mut self,
        call: SourceCall,
        crop: &str,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        self.answer("harvests_of_crop", call, |figures| {
            figures
                .harvests
                .iter()
                .filter(|harvest| harvest.crop == crop)
                .map(|harvest| harvest.id)
                .collect()
        })
        .await
    }

    async fn harvests_in_progress(
        &mut self,
        call: SourceCall,
        crop: &str,
        on: NaiveDate,
    ) -> Result<Vec<Harvest>, UseCaseError> {
        self.answer("harvests_in_progress", call, |figures| {
            figures
                .harvests
                .iter()
                .filter(|harvest| {
                    harvest.crop == crop && (harvest.starts_on..=harvest.ends_on).contains(&on)
                })
                .cloned()
                .collect()
        })
        .await
    }
}

#[async_trait]
impl ProductCatalog for FakeSources {
    async fn products(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<Vec<Product>, UseCaseError> {
        self.answer("products", call, |figures| {
            figures
                .products
                .iter()
                .filter(|product| ids.contains(&product.id))
                .cloned()
                .collect()
        })
        .await
    }

    async fn grain_products(&mut self, call: SourceCall) -> Result<Vec<Product>, UseCaseError> {
        self.answer("grain_products", call, |figures| {
            figures
                .products
                .iter()
                .filter(|product| product.crop.is_some())
                .cloned()
                .collect()
        })
        .await
    }
}

fn by_harvest<V: Copy>(
    harvest_ids: &[Uuid],
    product_ids: &[Uuid],
    figures: &HashMap<(Uuid, Uuid), V>,
) -> ByHarvest<V> {
    harvest_ids
        .iter()
        .map(|harvest_id| {
            let products = by_product(product_ids, |id| figures.get(&(*harvest_id, id)));
            (*harvest_id, products)
        })
        .collect()
}

fn by_product<'a, V: Copy + 'a>(
    product_ids: &[Uuid],
    find: impl Fn(Uuid) -> Option<&'a V>,
) -> HashMap<Uuid, V> {
    product_ids
        .iter()
        .filter_map(|id| find(*id).map(|value| (*id, *value)))
        .collect()
}

#[async_trait]
impl CatalogOptions for FakeSources {
    async fn accounts(&self, company_id: Uuid) -> Result<Vec<AccountOption>, UseCaseError> {
        Ok(self.read(|figures| {
            figures
                .accounts
                .keys()
                .filter(|_| company_id == figures.company_id)
                .map(|id| AccountOption {
                    id: *id,
                    name: "Conta corrente".to_string(),
                })
                .collect()
        }))
    }

    async fn categories(&self, company_id: Uuid) -> Result<Vec<CategoryOption>, UseCaseError> {
        Ok(self.read(|figures| {
            figures
                .category_options
                .iter()
                .filter(|_| company_id == figures.company_id)
                .cloned()
                .collect()
        }))
    }

    async fn products(&self, company_id: Uuid) -> Result<Vec<ProductOption>, UseCaseError> {
        Ok(self.read(|figures| {
            figures
                .products
                .iter()
                .filter(|_| company_id == figures.company_id)
                .map(|product| ProductOption {
                    id: product.id,
                    name: product.name.clone(),
                    crop: product.crop.clone(),
                    unit_label: "sc".to_string(),
                })
                .collect()
        }))
    }

    async fn harvests(&self, company_id: Uuid) -> Result<Vec<Harvest>, UseCaseError> {
        Ok(self.read(|figures| {
            figures
                .harvests
                .iter()
                .filter(|_| company_id == figures.company_id)
                .cloned()
                .collect()
        }))
    }
}
