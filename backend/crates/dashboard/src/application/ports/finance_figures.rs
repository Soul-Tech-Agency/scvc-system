use std::collections::{BTreeMap, HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;
use super::stock_figures::ThirdPartyGrain;
use crate::enterprise::value_objects::month_window::MonthWindow;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TitlesTotals {
    pub receivable_open: i128,
    pub payable_open: i128,
    pub receivable_overdue: i128,
    pub payable_overdue: i128,
}

/// What the payments carried besides the bills' own amount: paid and obtained on what the company
/// owes, received and given on what it is owed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InterestAndDiscounts {
    pub interest_paid: i128,
    pub interest_received: i128,
    pub discount_obtained: i128,
    pub discount_given: i128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpenContracts {
    pub to_deliver: i128,
    pub to_receive: i128,
    /// An open contract by value, which has no sacks to count: this one and the next.
    pub to_deliver_by_value: bool,
    pub to_receive_by_value: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Traded {
    pub quantity: i128,
    pub priced_quantity: i128,
    pub priced_value: i128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Position {
    pub bought: Traded,
    pub sold: Traded,
}

/// The grams withdrawn in a month. Those of one withdrawal undone come with its movement: only the
/// stock says whether the grain came back or just the charge was canceled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WithdrawnMonth {
    pub month: NaiveDate,
    pub undone_movement: Option<Uuid>,
    pub quantity: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthAmount {
    pub month: NaiveDate,
    pub amount: i128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TradesOfMonth {
    pub month: NaiveDate,
    pub trades: Position,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReceivingCapacity {
    pub total: Option<i128>,
    pub per_product: HashMap<Uuid, i128>,
    pub missing_board_prices: Vec<Uuid>,
}

/// Why one account has no balance to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountProblem {
    NotFound,
    /// A credit card: what it owes is in its bills.
    CardHasBills,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccountMonth {
    pub month: NaiveDate,
    pub money_in: i128,
    pub money_out: i128,
    pub balance: Option<i128>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountMonths {
    pub months: Vec<AccountMonth>,
    pub dated_ahead: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountBalance {
    pub id: Uuid,
    pub name: String,
    pub balance: i128,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenSchedule {
    pub overdue_to_30_days: i128,
    pub overdue_31_to_60_days: i128,
    pub overdue_61_to_90_days: i128,
    pub overdue_over_90_days: i128,
    pub by_month: BTreeMap<NaiveDate, i128>,
    pub later: i128,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenByDue {
    pub receivable: OpenSchedule,
    pub payable: OpenSchedule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryKind {
    Income,
    Expense,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CategoryAmount {
    pub month: NaiveDate,
    pub payroll: bool,
    pub amount: i128,
    /// The part of `amount` settled by an encontro de contas.
    pub encontro: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryMonths {
    pub id: Uuid,
    pub name: String,
    pub is_payroll: bool,
    pub outside: bool,
    pub amounts: Vec<CategoryAmount>,
}

pub type ByHarvest<V> = HashMap<Uuid, HashMap<Uuid, V>>;

/// `partner_id` is `None` for what has no partner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartnerAmount {
    pub partner_id: Option<Uuid>,
    pub amount: i128,
    /// The part of `amount` settled by an encontro de contas.
    pub encontro: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryOpen {
    pub id: Uuid,
    pub name: String,
    pub amount: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenSide {
    ToReceive,
    ToPay,
}

#[async_trait]
pub trait FinanceFigures: Send {
    async fn account_balance(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
    ) -> Result<Result<i128, AccountProblem>, UseCaseError>;

    /// What the credit cards owe, card by card, never below zero.
    async fn cards_owed(&mut self, call: SourceCall) -> Result<i128, UseCaseError>;

    /// Of the payments made in the window and not undone, those of payroll only when asked.
    async fn interest_and_discounts(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
        with_payroll: bool,
    ) -> Result<InterestAndDiscounts, UseCaseError>;

    /// One not removed, whether or not it owes.
    async fn has_credit_card(&mut self, call: SourceCall) -> Result<bool, UseCaseError>;

    async fn titles_totals(
        &mut self,
        call: SourceCall,
        due_until: Option<NaiveDate>,
        today: NaiveDate,
    ) -> Result<TitlesTotals, UseCaseError>;

    async fn open_contracts(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<ByHarvest<OpenContracts>, UseCaseError>;

    async fn unsigned_contracts(&mut self, call: SourceCall) -> Result<i64, UseCaseError>;

    /// The harvests with a closing in force, which raise no warning.
    async fn closed_harvests(&mut self, call: SourceCall) -> Result<Vec<Uuid>, UseCaseError>;

    async fn positions(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<ByHarvest<Position>, UseCaseError>;

    async fn shareholder_ids(&mut self, call: SourceCall) -> Result<HashSet<Uuid>, UseCaseError>;

    async fn receiving_capacity(
        &mut self,
        call: SourceCall,
        third_party_grain: &[ThirdPartyGrain],
    ) -> Result<ReceivingCapacity, UseCaseError>;

    async fn board_prices(
        &mut self,
        call: SourceCall,
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError>;

    async fn account_months(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Result<AccountMonths, AccountProblem>, UseCaseError>;

    async fn account_balances(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<AccountBalance>, UseCaseError>;

    async fn open_by_due(
        &mut self,
        call: SourceCall,
        today: NaiveDate,
        until: NaiveDate,
    ) -> Result<OpenByDue, UseCaseError>;

    async fn categories_by_month(
        &mut self,
        call: SourceCall,
        kind: CategoryKind,
        window: MonthWindow,
    ) -> Result<Vec<CategoryMonths>, UseCaseError>;

    async fn category_by_month(
        &mut self,
        call: SourceCall,
        category_id: Uuid,
        window: MonthWindow,
    ) -> Result<Option<CategoryMonths>, UseCaseError>;

    async fn paid_by_partner(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError>;

    async fn open_by_partner(
        &mut self,
        call: SourceCall,
        side: OpenSide,
    ) -> Result<Vec<PartnerAmount>, UseCaseError>;

    async fn payable_by_category(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<CategoryOpen>, UseCaseError>;

    async fn trades_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<TradesOfMonth>, UseCaseError>;

    /// The price in effect just before each of `ends`, in their order, and never one that starts
    /// after the evaluation.
    async fn board_prices_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        ends: &[DateTime<Utc>],
    ) -> Result<Vec<Option<i64>>, UseCaseError>;

    /// The grams bought of a product from each producer.
    async fn bought_by_producer(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError>;

    /// The grams sold of a product to each buyer; `None` has the sales without one.
    async fn sold_by_buyer(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        window: MonthWindow,
    ) -> Result<Vec<PartnerAmount>, UseCaseError>;

    async fn input_purchases_by_month(
        &mut self,
        call: SourceCall,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError>;

    /// The cents of the expenses of each plantio that has one; the payroll ones only `with_payroll`.
    async fn planting_expenses(
        &mut self,
        call: SourceCall,
        planting_ids: &[Uuid],
        with_payroll: bool,
    ) -> Result<HashMap<Uuid, i128>, UseCaseError>;

    async fn withdrawn_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<WithdrawnMonth>, UseCaseError>;
}
