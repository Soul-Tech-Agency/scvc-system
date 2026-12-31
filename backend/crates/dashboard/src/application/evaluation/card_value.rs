use uuid::Uuid;

use crate::application::ports::finance_figures::AccountProblem;
use crate::application::ports::harvest_calendar::Harvest;
use crate::enterprise::entities::references::Unusable;
use crate::enterprise::value_objects::amount::ArithmeticError;
use crate::enterprise::value_objects::unit::Unit;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    NotFound,
    NoBoardPrice(Option<Uuid>),
    NoPricedPurchase,
    NoPricedSale,
    NotServed,
    CardRemoved,
    CardNotUsable,
    CardHasBills,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Source,
    Deadline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestLine {
    pub harvest: Harvest,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Value(String),
    Lines(Vec<HarvestLine>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardState {
    Ok {
        shown: Shown,
        unit: Unit,
        mixed_units: Vec<Unit>,
    },
    NoPermission,
    Unavailable(Unavailable),
    Failed(Failure),
    NoCurrentHarvest,
    DivisionByZero,
    TooLarge,
}

impl From<Unusable> for CardState {
    fn from(problem: Unusable) -> Self {
        Self::Unavailable(match problem {
            Unusable::Removed => Unavailable::CardRemoved,
            _ => Unavailable::CardNotUsable,
        })
    }
}

impl From<AccountProblem> for CardState {
    fn from(problem: AccountProblem) -> Self {
        Self::Unavailable(match problem {
            AccountProblem::NotFound => Unavailable::NotFound,
            AccountProblem::CardHasBills => Unavailable::CardHasBills,
        })
    }
}

impl From<ArithmeticError> for CardState {
    fn from(error: ArithmeticError) -> Self {
        match error {
            ArithmeticError::DivisionByZero => Self::DivisionByZero,
            ArithmeticError::TooLarge => Self::TooLarge,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardValue {
    pub id: Uuid,
    pub state: CardState,
    pub harvests: Vec<Harvest>,
    /// The payroll amounts were left out: the member does not read payroll.
    pub payroll_hidden: bool,
    /// An open contract by value was left out: it has no sacks to count.
    pub by_value_left_out: bool,
}
