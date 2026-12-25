use chrono::NaiveDate;
use uuid::Uuid;

use super::card_value::CardState;
use super::history::History;
use crate::enterprise::value_objects::amount::ArithmeticError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    TransfersLeftOut,
    OneAccount,
    NotProfit,
    ExpectedCash,
    PayrollHidden,
    PayrollLeftOut,
    GrainAndWithheldLeftOut,
    MoneyDatedAhead,
    OffsetsIncluded,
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
        total: Total,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chart {
    pub empty: bool,
    pub notes: Vec<Note>,
    pub drawing: Drawing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartValue {
    pub id: Uuid,
    pub drawn: Result<Drawn, CardState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drawn {
    Chart(Chart),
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
