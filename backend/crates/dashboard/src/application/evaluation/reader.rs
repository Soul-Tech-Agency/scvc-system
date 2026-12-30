use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use tokio::time::Instant;
use uuid::Uuid;

use super::card_value::Failure;
use super::needs::MAX_SOURCE_CALLS;
use crate::application::ports::evaluation_sources::{EvaluationSession, SourceCall};
use crate::application::ports::field_figures::{PlantingCost, PlantingYield};
use crate::application::ports::finance_figures::{
    AccountBalance, AccountMonths, AccountProblem, ByHarvest, CategoryKind, CategoryMonths,
    CategoryOpen, InterestAndDiscounts, MonthAmount, OpenByDue, OpenContracts, OpenSide,
    PartnerAmount, Position, ReceivingCapacity, TitlesTotals, TradesOfMonth, WithdrawnMonth,
};
use crate::application::ports::harvest_calendar::Harvest;
use crate::application::ports::product_catalog::Product;
use crate::application::ports::stock_figures::{GrainStock, ThirdPartyGrain};
use crate::application::ports::weighing_figures::WeighedMonth;
use crate::enterprise::value_objects::formula::StockOwner;
use crate::enterprise::value_objects::month_window::MonthWindow;
use crate::enterprise::value_objects::ready_chart::ChartPeriod;

pub const EVALUATION_LIMIT: Duration = Duration::from_secs(20);
pub const CALL_LIMIT: Duration = Duration::from_secs(8);

type Memo<K, V> = HashMap<K, Result<V, Failure>>;
type ByProduct<V> = Arc<HashMap<Uuid, V>>;
type StockMonthsKey = (StockOwner, Uuid, Option<Uuid>, MonthWindow);

pub struct SourceReader {
    session: Box<dyn EvaluationSession>,
    company_id: Uuid,
    today: NaiveDate,
    reads_payroll: bool,
    deadline: Instant,
    calls: usize,
    product_ids: Vec<Uuid>,
    products: HashMap<Uuid, Product>,
    products_failure: Option<Failure>,
    harvests: HashMap<Uuid, Harvest>,
    harvests_failure: Option<Failure>,
    in_progress: Memo<String, Vec<Harvest>>,
    account_balances: Memo<Option<Uuid>, Result<i128, AccountProblem>>,
    cards_owed: Memo<(), i128>,
    interest_and_discounts: Memo<(), InterestAndDiscounts>,
    titles: Memo<Option<NaiveDate>, TitlesTotals>,
    open_contracts: Memo<Uuid, ByProduct<OpenContracts>>,
    unsigned_contracts: Memo<(), i64>,
    positions: Memo<Uuid, ByProduct<Position>>,
    shareholder_ids: Memo<(), Arc<Vec<Uuid>>>,
    third_party_grain: Memo<(), Arc<Vec<ThirdPartyGrain>>>,
    receiving_capacity: Memo<(), Arc<ReceivingCapacity>>,
    board_prices: Memo<(), ByProduct<i64>>,
    stock: Memo<(Option<Uuid>, StockOwner), ByProduct<i128>>,
    stock_months: Memo<StockMonthsKey, Vec<i128>>,
    board_months: Memo<(Uuid, MonthWindow), Vec<Option<i64>>>,
    negative_balances: Memo<(), i64>,
}

macro_rules! read {
    ($self:ident, $source:literal, $method:ident($($argument:expr),*)) => {
        match $self.next_call() {
            Ok(call) => $self
                .session
                .$method(call $(, $argument)*)
                .await
                .map_err(|error| failed($source, &error)),
            Err(failure) => Err(failure),
        }
    };
}

macro_rules! remembered {
    ($self:ident.$memo:ident[$key:expr], $read:expr) => {{
        let key = $key;
        if let Some(known) = $self.$memo.get(&key) {
            return known.clone();
        }
        let answer = $read;
        $self.$memo.insert(key, answer.clone());
        answer
    }};
}

impl SourceReader {
    pub fn new(
        session: Box<dyn EvaluationSession>,
        company_id: Uuid,
        today: NaiveDate,
        started: Instant,
    ) -> Self {
        Self {
            session,
            company_id,
            today,
            reads_payroll: false,
            deadline: started + EVALUATION_LIMIT,
            calls: 0,
            product_ids: Vec::new(),
            products: HashMap::new(),
            products_failure: None,
            harvests: HashMap::new(),
            harvests_failure: None,
            in_progress: HashMap::new(),
            account_balances: HashMap::new(),
            cards_owed: HashMap::new(),
            interest_and_discounts: HashMap::new(),
            titles: HashMap::new(),
            open_contracts: HashMap::new(),
            unsigned_contracts: HashMap::new(),
            positions: HashMap::new(),
            shareholder_ids: HashMap::new(),
            third_party_grain: HashMap::new(),
            receiving_capacity: HashMap::new(),
            board_prices: HashMap::new(),
            stock: HashMap::new(),
            stock_months: HashMap::new(),
            board_months: HashMap::new(),
            negative_balances: HashMap::new(),
        }
    }

    pub fn today(&self) -> NaiveDate {
        self.today
    }

    pub fn reads_payroll(&self) -> bool {
        self.reads_payroll
    }

    pub fn set_reads_payroll(&mut self, reads_payroll: bool) {
        self.reads_payroll = reads_payroll;
    }

    pub fn calls_left(&self) -> usize {
        MAX_SOURCE_CALLS.saturating_sub(self.calls)
    }

    pub async fn load_products(&mut self, ids: Vec<Uuid>) {
        if ids.is_empty() || !self.product_ids.is_empty() {
            return;
        }
        match read!(self, "products", products(&ids)) {
            Ok(products) => self.keep_products(products),
            Err(failure) => self.products_failure = Some(failure),
        }
        self.product_ids = ids;
    }

    pub async fn load_grain_products(&mut self) -> Result<Vec<Product>, Failure> {
        let mut products = read!(self, "grain products", grain_products())?;
        products.sort_by(|one, other| (&one.name, one.id).cmp(&(&other.name, other.id)));
        self.product_ids = products.iter().map(|product| product.id).collect();
        self.keep_products(products.clone());
        Ok(products)
    }

    fn keep_products(&mut self, products: Vec<Product>) {
        self.products = products
            .into_iter()
            .map(|product| (product.id, product))
            .collect();
    }

    pub fn products(&self) -> Result<&HashMap<Uuid, Product>, Failure> {
        match self.products_failure {
            Some(failure) => Err(failure),
            None => Ok(&self.products),
        }
    }

    pub async fn load_harvests(&mut self, ids: Vec<Uuid>) {
        if ids.is_empty() {
            return;
        }
        match read!(self, "harvests", harvests(&ids)) {
            Ok(harvests) => {
                self.harvests = harvests
                    .into_iter()
                    .map(|harvest| (harvest.id, harvest))
                    .collect();
            }
            Err(failure) => self.harvests_failure = Some(failure),
        }
    }

    pub fn harvest(&self, id: Uuid) -> Result<Option<&Harvest>, Failure> {
        match self.harvests_failure {
            Some(failure) => Err(failure),
            None => Ok(self.harvests.get(&id)),
        }
    }

    pub async fn load_harvests_in_progress(&mut self, crops: BTreeSet<String>) {
        for crop in crops {
            self.harvests_in_progress(&crop).await.ok();
        }
    }

    pub async fn harvests_in_progress(&mut self, crop: &str) -> Result<Vec<Harvest>, Failure> {
        remembered!(
            self.in_progress[crop.to_string()],
            read!(
                self,
                "harvests in progress",
                harvests_in_progress(crop, self.today)
            )
            .map(|mut harvests| {
                harvests.sort_by(|one, other| {
                    (one.starts_on, &one.name, one.id).cmp(&(
                        other.starts_on,
                        &other.name,
                        other.id,
                    ))
                });
                harvests
            })
        )
    }

    pub async fn account_balance(
        &mut self,
        account_id: Option<Uuid>,
    ) -> Result<Result<i128, AccountProblem>, Failure> {
        remembered!(
            self.account_balances[account_id],
            read!(self, "account balance", account_balance(account_id))
        )
    }

    pub async fn cards_owed(&mut self) -> Result<i128, Failure> {
        remembered!(self.cards_owed[()], read!(self, "cards owed", cards_owed()))
    }

    /// Of the current month, by the day of the payment.
    pub async fn interest_and_discounts(&mut self) -> Result<InterestAndDiscounts, Failure> {
        let month = MonthWindow::of(self.today, ChartPeriod::ThisMonth);
        remembered!(
            self.interest_and_discounts[()],
            read!(
                self,
                "interest and discounts",
                interest_and_discounts(month, self.reads_payroll)
            )
        )
    }

    pub async fn has_credit_card(&mut self) -> Result<bool, Failure> {
        read!(self, "credit card", has_credit_card())
    }

    pub async fn titles(&mut self, due_until: Option<NaiveDate>) -> Result<TitlesTotals, Failure> {
        remembered!(
            self.titles[due_until],
            read!(self, "titles totals", titles_totals(due_until, self.today))
        )
    }

    pub async fn open_contracts(
        &mut self,
        harvest_id: Uuid,
    ) -> Result<ByProduct<OpenContracts>, Failure> {
        if let Some(known) = self.open_contracts.get(&harvest_id) {
            return known.clone();
        }
        let ids = self.known_harvest_ids(harvest_id, &self.open_contracts);
        let answer = read!(
            self,
            "open contracts",
            open_contracts(&ids, &self.product_ids)
        );
        keep_by_harvest(&mut self.open_contracts, ids, answer);
        self.open_contracts
            .get(&harvest_id)
            .cloned()
            .unwrap_or(Err(Failure::Source))
    }

    pub async fn unsigned_contracts(&mut self) -> Result<i64, Failure> {
        remembered!(
            self.unsigned_contracts[()],
            read!(self, "unsigned contracts", unsigned_contracts())
        )
    }

    pub async fn positions(&mut self, harvest_id: Uuid) -> Result<ByProduct<Position>, Failure> {
        if let Some(known) = self.positions.get(&harvest_id) {
            return known.clone();
        }
        let ids = self.known_harvest_ids(harvest_id, &self.positions);
        let answer = read!(self, "harvest position", positions(&ids, &self.product_ids));
        keep_by_harvest(&mut self.positions, ids, answer);
        self.positions
            .get(&harvest_id)
            .cloned()
            .unwrap_or(Err(Failure::Source))
    }

    fn known_harvest_ids<V>(&self, asked: Uuid, read: &Memo<Uuid, ByProduct<V>>) -> Vec<Uuid> {
        let in_progress = self.in_progress.values().flatten().flatten();
        let known: BTreeSet<Uuid> = self
            .harvests
            .values()
            .chain(in_progress)
            .map(|harvest| harvest.id)
            .chain([asked])
            .filter(|id| !read.contains_key(id))
            .collect();
        known.into_iter().collect()
    }

    async fn shareholder_ids(&mut self) -> Result<Arc<Vec<Uuid>>, Failure> {
        remembered!(
            self.shareholder_ids[()],
            read!(self, "shareholders", shareholder_ids())
                .map(|ids| Arc::new(ids.into_iter().collect()))
        )
    }

    async fn third_party_grain(&mut self) -> Result<Arc<Vec<ThirdPartyGrain>>, Failure> {
        remembered!(
            self.third_party_grain[()],
            read!(self, "third-party grain", third_party_grain()).map(Arc::new)
        )
    }

    pub async fn receiving_capacity(&mut self) -> Result<Arc<ReceivingCapacity>, Failure> {
        let grain = self.third_party_grain().await?;
        remembered!(
            self.receiving_capacity[()],
            read!(self, "receiving capacity", receiving_capacity(&grain)).map(Arc::new)
        )
    }

    pub async fn board_prices(&mut self) -> Result<ByProduct<i64>, Failure> {
        remembered!(
            self.board_prices[()],
            read!(self, "board prices", board_prices(&self.product_ids)).map(Arc::new)
        )
    }

    pub async fn stock(
        &mut self,
        harvest_id: Option<Uuid>,
        owner: StockOwner,
    ) -> Result<ByProduct<i128>, Failure> {
        let left_out = match owner {
            StockOwner::Company => Arc::default(),
            StockOwner::ThirdParties => self.shareholder_ids().await?,
        };
        remembered!(
            self.stock[(harvest_id, owner)],
            read!(
                self,
                "stock",
                stock(harvest_id, owner, &left_out, &self.product_ids)
            )
            .map(Arc::new)
        )
    }

    pub async fn negative_balances(&mut self) -> Result<i64, Failure> {
        remembered!(
            self.negative_balances[()],
            match read!(self, "closed harvests", closed_harvests()) {
                Ok(closed) => read!(self, "negative balances", negative_balances(&closed)),
                Err(failure) => Err(failure),
            }
        )
    }

    pub async fn account_months(
        &mut self,
        account_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Result<AccountMonths, AccountProblem>, Failure> {
        read!(self, "account months", account_months(account_id, window))
    }

    pub async fn account_balances(&mut self) -> Result<Vec<AccountBalance>, Failure> {
        read!(self, "account balances", account_balances())
    }

    pub async fn open_by_due(&mut self, until: NaiveDate) -> Result<OpenByDue, Failure> {
        read!(self, "open by due", open_by_due(self.today, until))
    }

    pub async fn categories_by_month(
        &mut self,
        kind: CategoryKind,
        window: MonthWindow,
    ) -> Result<Vec<CategoryMonths>, Failure> {
        read!(
            self,
            "categories by month",
            categories_by_month(kind, window)
        )
    }

    pub async fn category_by_month(
        &mut self,
        category_id: Uuid,
        window: MonthWindow,
    ) -> Result<Option<CategoryMonths>, Failure> {
        read!(
            self,
            "category by month",
            category_by_month(category_id, window)
        )
    }

    pub async fn paid_by_partner(
        &mut self,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, Failure> {
        read!(self, "paid by partner", paid_by_partner(window))
    }

    pub async fn open_by_partner(&mut self, side: OpenSide) -> Result<Vec<PartnerAmount>, Failure> {
        read!(self, "open by partner", open_by_partner(side))
    }

    pub async fn payable_by_category(&mut self) -> Result<Vec<CategoryOpen>, Failure> {
        read!(self, "payable by category", payable_by_category())
    }

    pub async fn partner_names(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, Failure> {
        read!(self, "partner names", partner_names(ids))
    }

    pub async fn trades_by_month(
        &mut self,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<TradesOfMonth>, Failure> {
        read!(
            self,
            "trades by month",
            trades_by_month(product_id, harvest_id, window)
        )
    }

    pub async fn board_prices_by_month(
        &mut self,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<Option<i64>>, Failure> {
        remembered!(
            self.board_months[(product_id, window)],
            read!(
                self,
                "board prices by month",
                board_prices_by_month(product_id, &window.ends())
            )
        )
    }

    pub async fn board_prices_of(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, i64>, Failure> {
        read!(self, "board prices", board_prices(ids))
    }

    pub async fn stock_by_month(
        &mut self,
        owner: StockOwner,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<i128>, Failure> {
        let ends = window.ends();
        remembered!(
            self.stock_months[(owner, product_id, harvest_id, window)],
            match owner {
                StockOwner::Company => read!(
                    self,
                    "own stock by month",
                    own_stock_by_month(product_id, harvest_id, &ends)
                ),
                StockOwner::ThirdParties => {
                    let left_out = self.shareholder_ids().await?;
                    read!(
                        self,
                        "third-party stock by month",
                        third_party_stock_by_month(product_id, harvest_id, &ends, &left_out)
                    )
                }
            }
        )
    }

    pub async fn grain_stock(&mut self) -> Result<Vec<GrainStock>, Failure> {
        read!(self, "grain stock", grain_stock())
    }

    pub async fn bought_by_producer(
        &mut self,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, Failure> {
        read!(
            self,
            "bought by producer",
            bought_by_producer(product_id, window)
        )
    }

    pub async fn sold_by_buyer(
        &mut self,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, Failure> {
        read!(self, "sold by buyer", sold_by_buyer(product_id, window))
    }

    pub async fn input_purchases_by_month(
        &mut self,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, Failure> {
        read!(
            self,
            "input purchases by month",
            input_purchases_by_month(window)
        )
    }

    pub async fn losses_by_month(
        &mut self,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, Failure> {
        read!(
            self,
            "losses by month",
            losses_by_month(product_id, harvest_id, window)
        )
    }

    pub async fn weighed_by_month(
        &mut self,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<WeighedMonth>, Failure> {
        read!(
            self,
            "weighed by month",
            weighed_by_month(product_id, window)
        )
    }

    pub async fn harvests_of_crop(&mut self, crop: &str) -> Result<Vec<Uuid>, Failure> {
        read!(self, "harvests of a crop", harvests_of_crop(crop))
    }

    pub async fn harvested_by_month(
        &mut self,
        harvest_ids: &[Uuid],
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, Failure> {
        read!(
            self,
            "harvested by month",
            harvested_by_month(harvest_ids, window)
        )
    }

    pub async fn planting_costs(&mut self, harvest_id: Uuid) -> Result<Vec<PlantingCost>, Failure> {
        read!(self, "planting costs", planting_costs(harvest_id))
    }

    pub async fn planting_expenses(
        &mut self,
        planting_ids: &[Uuid],
        with_payroll: bool,
    ) -> Result<HashMap<Uuid, i128>, Failure> {
        read!(
            self,
            "planting expenses",
            planting_expenses(planting_ids, with_payroll)
        )
    }

    pub async fn planting_yields(
        &mut self,
        harvest_id: Uuid,
    ) -> Result<Vec<PlantingYield>, Failure> {
        read!(self, "planting yields", planting_yields(harvest_id))
    }

    pub async fn withdrawn_by_month(
        &mut self,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<WithdrawnMonth>, Failure> {
        read!(
            self,
            "withdrawn by month",
            withdrawn_by_month(product_id, harvest_id, window)
        )
    }

    pub async fn reversed_movements(
        &mut self,
        movement_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, Failure> {
        read!(self, "reversed movements", reversed_movements(movement_ids))
    }

    fn next_call(&mut self) -> Result<SourceCall, Failure> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left < Duration::from_millis(1) {
            return Err(Failure::Deadline);
        }
        if self.calls_left() == 0 {
            tracing::error!("a dashboard evaluation reached its limit of source calls");
            return Err(Failure::Source);
        }
        self.calls = self.calls.saturating_add(1);
        Ok(SourceCall {
            company_id: self.company_id,
            time_limit: left.min(CALL_LIMIT),
        })
    }
}

fn keep_by_harvest<V>(
    memo: &mut Memo<Uuid, ByProduct<V>>,
    harvest_ids: Vec<Uuid>,
    answer: Result<ByHarvest<V>, Failure>,
) {
    match answer {
        Ok(mut products) => memo.extend(harvest_ids.into_iter().map(|id| {
            let products = products.remove(&id).unwrap_or_default();
            (id, Ok(Arc::new(products)))
        })),
        Err(failure) => memo.extend(harvest_ids.into_iter().map(|id| (id, Err(failure)))),
    }
}

fn failed(source: &'static str, error: &UseCaseError) -> Failure {
    tracing::warn!(source, error = %error, "a dashboard source failed");
    Failure::Source
}
