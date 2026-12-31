use chrono::NaiveDate;
use uuid::Uuid;

use super::card_value::CardState;
use super::history::History;
use crate::enterprise::value_objects::amount::ArithmeticError;
use crate::enterprise::value_objects::unit::Unit;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    TransfersLeftOut,
    OneAccount,
    NotProfit,
    ExpectedCash,
    PayrollHidden,
    PayrollLeftOut,
    CardBillsLeftOut,
    GrainAndWithheldLeftOut,
    MoneyDatedAhead,
    OffsetsIncluded,
    OnlyPriced,
    TodaysShareholders,
    FarmOwnStock,
    CompanyStock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delay {
    To30,
    To60,
    To90,
    Over90,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Month { month: NaiveDate, in_progress: bool },
    Overdue,
    Later,
    Late(Delay),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    NoAccount,
    NoPricedPurchase,
    NoPricedSale,
    NoBoardPrice,
    DivisionByZero,
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesKey {
    MoneyIn,
    MoneyOut,
    Balance,
    ToReceive,
    ToPay,
    Left,
    Expected,
    Expenses,
    Category,
    Value,
    Bought,
    Sold,
    Stock,
    Price,
    WeighedIn,
    WeighedOut,
    Lost,
    Inputs,
    Harvested,
    Withdrawn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    pub key: SeriesKey,
    pub points: Vec<Result<String, Missing>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarName {
    Text(String),
    Personnel,
    NoPartner,
    RemovedPartner,
    NoHarvest,
    Hidden,
}

/// The product and the harvest the chart was saved with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chosen {
    pub product: Option<BarName>,
    pub harvest: Option<BarName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    pub key: String,
    pub name: BarName,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rest {
    pub count: usize,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Total {
    pub without_personnel: bool,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dates {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drawing {
    Columns {
        columns: Vec<Column>,
        series: Vec<Series>,
    },
    Bars {
        period: Option<Dates>,
        bars: Vec<Bar>,
        rest: Option<Rest>,
        total: Option<Total>,
        left_out: usize,
        without_price: Vec<BarName>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chart {
    pub unit: Unit,
    pub chosen: Chosen,
    pub empty: bool,
    pub notes: Vec<Note>,
    pub drawing: Drawing,
    /// How much of what is drawn was paid or received by encontro de contas; `None` without any.
    pub encontro: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartValue {
    pub id: Uuid,
    pub drawn: Result<Drawn, CardState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drawn {
    Chart(Box<Chart>),
    History(Box<History>),
}

impl From<ArithmeticError> for Missing {
    fn from(error: ArithmeticError) -> Self {
        match error {
            ArithmeticError::DivisionByZero => Self::DivisionByZero,
            ArithmeticError::TooLarge => Self::TooLarge,
        }
    }
}
