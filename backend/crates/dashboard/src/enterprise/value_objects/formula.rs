#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use chrono::NaiveDate;
use shared_kernel::DomainError;
use uuid::Uuid;

use super::amount::{Amount, ArithmeticError, Constant};
use super::metric::{Metric, Param};
use super::unit::{Operator, ResultUnit, Unit};

pub const MAX_LEAVES: usize = 12;
pub const MAX_DEPTH: usize = 24;
const MAX_PLACES: u32 = 6;

macro_rules! choices {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

choices!(Aggregate { Sum => "sum", Average => "avg", Smallest => "min", Largest => "max" });
choices!(Comparator {
    Equal => "eq",
    NotEqual => "ne",
    Less => "lt",
    LessOrEqual => "le",
    Greater => "gt",
    GreaterOrEqual => "ge",
});
choices!(StockOwner { Company => "company", ThirdParties => "third_parties" });
choices!(QuantityUnit { Kilogram => "kg", Sack => "sc", Ton => "t" });
choices!(SeasonChoice { First => "first", Second => "second", Third => "third", Untyped => "none" });

impl Aggregate {
    fn name(self) -> &'static str {
        match self {
            Self::Sum => "SOMA",
            Self::Average => "MÉDIA",
            Self::Smallest => "MÍNIMO",
            Self::Largest => "MÁXIMO",
        }
    }
}

impl Comparator {
    fn holds(self, left: Amount, right: Amount) -> bool {
        match self {
            Self::Equal => left == right,
            Self::NotEqual => left != right,
            Self::Less => left < right,
            Self::LessOrEqual => left <= right,
            Self::Greater => left > right,
            Self::GreaterOrEqual => left >= right,
        }
    }
}

/// The decimal places of a rounding inside a formula, from 0 to 6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Places(u32);

impl Places {
    pub fn parse(text: &str) -> Option<Self> {
        let places = text.parse().ok().filter(|places| *places <= MAX_PLACES)?;
        (text.len() == 1).then_some(Self(places))
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

impl SeasonChoice {
    pub const ALL: [SeasonChoice; 4] = [Self::First, Self::Second, Self::Third, Self::Untyped];

    pub fn of(season: Option<&str>) -> Option<Self> {
        season.map_or(Some(Self::Untyped), Self::parse)
    }
}

impl From<QuantityUnit> for Unit {
    fn from(unit: QuantityUnit) -> Self {
        match unit {
            QuantityUnit::Kilogram => Self::Kilogram,
            QuantityUnit::Sack => Self::Sack,
            QuantityUnit::Ton => Self::Ton,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HarvestChoice {
    Current,
    Fixed(Uuid),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Params {
    pub account_id: Option<Uuid>,
    pub due_until: Option<NaiveDate>,
    pub product_id: Option<Uuid>,
    pub harvest: Option<HarvestChoice>,
    pub season: Option<SeasonChoice>,
    pub owner: Option<StockOwner>,
    pub unit: Option<QuantityUnit>,
    pub category_id: Option<Uuid>,
}

impl Params {
    fn given(&self) -> impl Iterator<Item = Param> {
        [
            (self.account_id.is_some(), Param::AccountId),
            (self.due_until.is_some(), Param::DueUntil),
            (self.product_id.is_some(), Param::ProductId),
            (self.harvest.is_some(), Param::Harvest),
            (self.season.is_some(), Param::Season),
            (self.owner.is_some(), Param::Owner),
            (self.unit.is_some(), Param::Unit),
            (self.category_id.is_some(), Param::CategoryId),
        ]
        .into_iter()
        .filter_map(|(given, param)| given.then_some(param))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MetricLeaf {
    metric: Metric,
    params: Params,
}

impl MetricLeaf {
    pub fn new(metric: Metric, params: Params, field: &'static str) -> Result<Self, DomainError> {
        if params.given().any(|param| !metric.takes(param)) {
            return Err(invalid(
                field,
                "Este número não aceita um dos filtros informados.",
            ));
        }
        if metric.needs(Param::ProductId) && params.product_id.is_none() {
            return Err(invalid(field, "Escolha o produto."));
        }
        if metric.needs(Param::Owner) && params.owner.is_none() {
            return Err(invalid(
                field,
                "Escolha entre o estoque próprio e o de terceiros.",
            ));
        }
        if metric.needs(Param::CategoryId) && params.category_id.is_none() {
            return Err(invalid(field, "Escolha a categoria."));
        }
        if params.season.is_some() && matches!(params.harvest, Some(HarvestChoice::Fixed(_))) {
            return Err(invalid(
                field,
                "Escolha o tipo de safra só com a safra atual.",
            ));
        }
        Ok(Self { metric, params })
    }

    pub fn metric(&self) -> Metric {
        self.metric
    }

    pub fn params(&self) -> &Params {
        &self.params
    }

    /// The stock of third parties has none: who is a sócio has no dates, so a change today would
    /// change every past month.
    pub fn has_month_end(&self) -> bool {
        self.metric.has_month_end() && self.params.owner != Some(StockOwner::ThirdParties)
    }

    pub fn reads_current_harvest(&self) -> bool {
        self.metric.takes(Param::Harvest)
            && !matches!(self.params.harvest, Some(HarvestChoice::Fixed(_)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Formula {
    Metric(MetricLeaf),
    Constant(Constant),
    /// Another card of the same dashboard. It has no value, figure or unit until `References` puts
    /// that card's formula in its place.
    Card(Uuid),
    Operation {
        operator: Operator,
        args: Vec<Formula>,
    },
    Aggregate {
        function: Aggregate,
        args: Vec<Formula>,
    },
    If {
        condition: Box<Comparison>,
        then: Box<Formula>,
        otherwise: Box<Formula>,
    },
    IfError {
        value: Box<Formula>,
        fallback: Box<Formula>,
    },
    Absolute(Box<Formula>),
    Round {
        value: Box<Formula>,
        places: Places,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub comparator: Comparator,
    pub left: Formula,
    pub right: Formula,
}

impl Formula {
    pub fn operation(
        operator: Operator,
        args: Vec<Formula>,
        field: &'static str,
    ) -> Result<Self, DomainError> {
        if !operator.takes(args.len()) {
            return Err(invalid(
                field,
                "Uma operação da fórmula tem números a mais ou a menos.",
            ));
        }
        Ok(Self::Operation { operator, args })
    }

    pub fn aggregate(
        function: Aggregate,
        args: Vec<Formula>,
        field: &'static str,
    ) -> Result<Self, DomainError> {
        if args.len() < 2 {
            let name = function.name();
            return Err(invalid(
                field,
                &format!(
                    "{name} precisa de pelo menos dois números, separados por ponto e vírgula."
                ),
            ));
        }
        Ok(Self::Aggregate { function, args })
    }

    pub fn within_limits(self, field: &'static str) -> Result<Self, DomainError> {
        if self.leaves() > MAX_LEAVES {
            return Err(too_many_numbers(field));
        }
        if self.levels(&|_| 1) > MAX_DEPTH {
            return Err(too_deep(field));
        }
        Ok(self)
    }

    /// The numbers of the formula, a card used counting as one.
    pub fn leaves(&self) -> usize {
        self.numbers(&|_| 1)
    }

    /// The numbers of the formula, with those of each card it uses.
    pub fn numbers(&self, of_card: &impl Fn(Uuid) -> usize) -> usize {
        match self {
            Self::Metric(_) | Self::Constant(_) => 1,
            Self::Card(id) => of_card(*id),
            Self::Round { value, .. } => value.numbers(of_card).saturating_add(1),
            _ => self
                .parts()
                .into_iter()
                .map(|part| part.numbers(of_card))
                .fold(0, usize::saturating_add),
        }
    }

    /// The depth of the formula, with that of each card it uses.
    pub fn levels(&self, of_card: &impl Fn(Uuid) -> usize) -> usize {
        match self {
            Self::Metric(_) | Self::Constant(_) => 1,
            Self::Card(id) => of_card(*id),
            Self::If {
                condition,
                then,
                otherwise,
            } => condition
                .left
                .levels(of_card)
                .max(condition.right.levels(of_card))
                .saturating_add(1)
                .max(then.levels(of_card))
                .max(otherwise.levels(of_card))
                .saturating_add(1),
            _ => self
                .parts()
                .into_iter()
                .map(|part| part.levels(of_card))
                .max()
                .unwrap_or_default()
                .saturating_add(1),
        }
    }

    /// The cards the formula itself uses.
    pub fn cards(&self) -> Vec<Uuid> {
        match self {
            Self::Card(id) => vec![*id],
            _ => self.parts().into_iter().flat_map(Self::cards).collect(),
        }
    }

    /// The formula with another in the place of each card it uses.
    pub fn with_cards(&self, of_card: &impl Fn(Uuid) -> Formula) -> Formula {
        let inner = |formula: &Formula| formula.with_cards(of_card);
        let boxed = |formula: &Formula| Box::new(inner(formula));
        match self {
            Self::Metric(_) | Self::Constant(_) => self.clone(),
            Self::Card(id) => of_card(*id),
            Self::Operation { operator, args } => Self::Operation {
                operator: *operator,
                args: args.iter().map(inner).collect(),
            },
            Self::Aggregate { function, args } => Self::Aggregate {
                function: *function,
                args: args.iter().map(inner).collect(),
            },
            Self::If {
                condition,
                then,
                otherwise,
            } => Self::If {
                condition: Box::new(Comparison {
                    comparator: condition.comparator,
                    left: inner(&condition.left),
                    right: inner(&condition.right),
                }),
                then: boxed(then),
                otherwise: boxed(otherwise),
            },
            Self::IfError { value, fallback } => Self::IfError {
                value: boxed(value),
                fallback: boxed(fallback),
            },
            Self::Absolute(value) => Self::Absolute(boxed(value)),
            Self::Round { value, places } => Self::Round {
                value: boxed(value),
                places: *places,
            },
        }
    }

    /// Every formula inside this one, those of a condition and of a side not chosen included.
    fn parts(&self) -> Vec<&Formula> {
        match self {
            Self::Metric(_) | Self::Constant(_) | Self::Card(_) => Vec::new(),
            Self::Operation { args, .. } | Self::Aggregate { args, .. } => args.iter().collect(),
            Self::If {
                condition,
                then,
                otherwise,
            } => vec![
                &condition.left,
                &condition.right,
                then.as_ref(),
                otherwise.as_ref(),
            ],
            Self::IfError { value, fallback } => vec![value.as_ref(), fallback.as_ref()],
            Self::Absolute(value) | Self::Round { value, .. } => vec![value.as_ref()],
        }
    }

    pub fn metrics(&self) -> Vec<MetricLeaf> {
        match self {
            Self::Metric(leaf) => vec![*leaf],
            _ => self.parts().into_iter().flat_map(Self::metrics).collect(),
        }
    }

    /// Whether the value is made only of fixed numbers, whatever a condition compares.
    fn is_fixed(&self) -> bool {
        match self {
            Self::Metric(_) | Self::Card(_) => false,
            Self::Constant(_) => true,
            Self::If {
                then, otherwise, ..
            } => then.is_fixed() && otherwise.is_fixed(),
            _ => self.parts().into_iter().all(Self::is_fixed),
        }
    }

    pub fn single_metric(&self) -> Option<MetricLeaf> {
        match self {
            Self::Metric(leaf) => Some(*leaf),
            _ => None,
        }
    }

    pub fn unit(&self, of: &impl Fn(&MetricLeaf) -> Unit) -> ResultUnit {
        match self {
            Self::Metric(leaf) => ResultUnit::of(of(leaf)),
            Self::Constant(_) | Self::Card(_) => ResultUnit::of(Unit::None),
            Self::Operation { operator, args } => {
                ResultUnit::combine(*operator, args.iter().map(|arg| arg.unit(of)).collect())
            }
            Self::Aggregate { function, args } => match function {
                Aggregate::Sum | Aggregate::Average => ResultUnit::combine(
                    Operator::Add,
                    args.iter().map(|arg| arg.unit(of)).collect(),
                ),
                Aggregate::Smallest | Aggregate::Largest => common_unit(args, of),
            },
            Self::If {
                condition,
                then,
                otherwise,
            } => common_unit([then.as_ref(), otherwise.as_ref()], of)
                .warned_by(common_unit([&condition.left, &condition.right], of)),
            Self::IfError { value, fallback } => {
                common_unit([value.as_ref(), fallback.as_ref()], of)
            }
            Self::Absolute(value) | Self::Round { value, .. } => value.unit(of),
        }
    }

    pub fn amount(
        &self,
        of: &impl Fn(&MetricLeaf) -> Result<Amount, ArithmeticError>,
    ) -> Result<Amount, ArithmeticError> {
        match self {
            Self::Metric(leaf) => of(leaf),
            Self::Constant(constant) => Ok(constant.amount()),
            Self::Card(_) => Err(ArithmeticError::TooLarge),
            Self::Operation { operator, args } => folded(
                args,
                of,
                match operator {
                    Operator::Add => Amount::plus,
                    Operator::Subtract => Amount::minus,
                    Operator::Multiply => Amount::times,
                    Operator::Divide => Amount::divided_by,
                },
            ),
            Self::Aggregate { function, args } => match function {
                Aggregate::Sum => folded(args, of, Amount::plus),
                Aggregate::Average => {
                    let count =
                        i128::try_from(args.len()).map_err(|_| ArithmeticError::TooLarge)?;
                    folded(args, of, Amount::plus)?.divided_by(Amount::integer(count)?)
                }
                Aggregate::Smallest => folded(args, of, |least, amount| Ok(least.min(amount))),
                Aggregate::Largest => folded(args, of, |most, amount| Ok(most.max(amount))),
            },
            Self::If {
                condition,
                then,
                otherwise,
            } => {
                let (left, right) = (condition.left.amount(of)?, condition.right.amount(of)?);
                if condition.comparator.holds(left, right) {
                    then.amount(of)
                } else {
                    otherwise.amount(of)
                }
            }
            Self::IfError { value, fallback } => match value.amount(of) {
                Err(ArithmeticError::DivisionByZero) => fallback.amount(of),
                answered => answered,
            },
            Self::Absolute(value) => value.amount(of).map(Amount::absolute),
            Self::Round { value, places } => value.amount(of)?.rounded_to(places.get()),
        }
    }
}

/// The unit of sides that are one figure or another: fixed numbers take the unit of the others.
fn common_unit<'a>(
    sides: impl IntoIterator<Item = &'a Formula>,
    of: &impl Fn(&MetricLeaf) -> Unit,
) -> ResultUnit {
    let (fixed, measured): (Vec<&Formula>, Vec<&Formula>) =
        sides.into_iter().partition(|side| side.is_fixed());
    let units = |sides: Vec<&Formula>| -> Vec<ResultUnit> {
        sides.into_iter().map(|side| side.unit(of)).collect()
    };
    let common = if measured.is_empty() {
        ResultUnit::of(Unit::None)
    } else {
        ResultUnit::combine(Operator::Add, units(measured))
    };
    units(fixed).into_iter().fold(common, ResultUnit::warned_by)
}

fn folded(
    args: &[Formula],
    of: &impl Fn(&MetricLeaf) -> Result<Amount, ArithmeticError>,
    step: impl Fn(Amount, Amount) -> Result<Amount, ArithmeticError>,
) -> Result<Amount, ArithmeticError> {
    let mut amounts = args.iter().map(|arg| arg.amount(of));
    let first = amounts.next().unwrap_or(Err(ArithmeticError::TooLarge))?;
    amounts.try_fold(first, |total, amount| step(total, amount?))
}

pub fn too_many_numbers(field: &'static str) -> DomainError {
    invalid(field, "A fórmula tem números demais. O máximo é 12.")
}

pub fn too_deep(field: &'static str) -> DomainError {
    invalid(
        field,
        "A fórmula tem parênteses ou funções demais, uns dentro dos outros. Simplifique a fórmula para salvar.",
    )
}

pub fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]
mod tests {
    use super::*;

    const FIELD: &str = "cards/0/formula";

    fn constant(text: &str) -> Formula {
        Formula::Constant(Constant::parse(text).unwrap())
    }

    fn operation(operator: Operator, args: Vec<Formula>) -> Formula {
        Formula::operation(operator, args, FIELD).unwrap()
    }

    fn value(formula: &Formula) -> Result<Amount, ArithmeticError> {
        formula.amount(&|_| Err(ArithmeticError::TooLarge))
    }

    fn message(error: DomainError) -> String {
        error.to_string()
    }

    #[test]
    fn a_metric_refuses_params_it_does_not_take_and_misses_the_ones_it_needs() {
        let product_id = Some(Uuid::now_v7());
        for (metric, params) in [
            (
                Metric::AccountBalance,
                Params {
                    product_id,
                    ..Params::default()
                },
            ),
            (Metric::BoardPrice, Params::default()),
            (
                Metric::Stock,
                Params {
                    product_id,
                    ..Params::default()
                },
            ),
            (
                Metric::ContractsToDeliver,
                Params {
                    product_id,
                    harvest: Some(HarvestChoice::Fixed(Uuid::now_v7())),
                    season: Some(SeasonChoice::First),
                    ..Params::default()
                },
            ),
        ] {
            assert!(
                MetricLeaf::new(metric, params, FIELD).is_err(),
                "{metric:?}"
            );
        }
        assert!(MetricLeaf::new(Metric::ReceivingCapacity, Params::default(), FIELD).is_ok());
    }

    #[test]
    fn an_operation_takes_2_to_8_args_or_exactly_2() {
        for (operator, args, accepted) in [
            (Operator::Add, 1, false),
            (Operator::Add, 2, true),
            (Operator::Multiply, 8, true),
            (Operator::Multiply, 9, false),
            (Operator::Subtract, 3, false),
            (Operator::Divide, 2, true),
            (Operator::Divide, 0, false),
        ] {
            assert_eq!(
                Formula::operation(operator, vec![constant("1"); args], FIELD).is_ok(),
                accepted,
                "{operator:?} {args}"
            );
        }
    }

    #[test]
    fn a_formula_has_at_most_12_leaves_at_any_shape() {
        let chain = |leaves: usize| {
            (1..leaves).fold(constant("1"), |formula, _| {
                operation(Operator::Subtract, vec![formula, constant("1")])
            })
        };

        assert!(chain(12).within_limits(FIELD).is_ok());
        assert!(message(chain(13).within_limits(FIELD).unwrap_err()).contains("números demais"));
    }

    fn aggregate(function: Aggregate, args: &[&str]) -> Formula {
        let args = args.iter().map(|text| constant(text)).collect();
        Formula::aggregate(function, args, FIELD).unwrap()
    }

    fn choice(comparator: Comparator, sides: [&str; 2], then: Formula, or: Formula) -> Formula {
        Formula::If {
            condition: Box::new(Comparison {
                comparator,
                left: constant(sides[0]),
                right: constant(sides[1]),
            }),
            then: Box::new(then),
            otherwise: Box::new(or),
        }
    }

    fn if_error(value: Formula, fallback: Formula) -> Formula {
        Formula::IfError {
            value: Box::new(value),
            fallback: Box::new(fallback),
        }
    }

    fn round(value: Formula, places: &str) -> Formula {
        Formula::Round {
            value: Box::new(value),
            places: Places::parse(places).unwrap(),
        }
    }

    fn zero_divisor() -> Formula {
        operation(Operator::Divide, vec![constant("1"), constant("0")])
    }

    fn huge() -> Formula {
        operation(Operator::Multiply, vec![constant("9999999999999"); 3])
    }

    #[test]
    fn a_formula_is_at_most_24_deep() {
        let nested = |levels: usize| {
            (1..levels).fold(constant("1"), |formula, _| {
                Formula::Absolute(Box::new(formula))
            })
        };
        let condition = |levels: usize| Formula::If {
            condition: Box::new(Comparison {
                comparator: Comparator::Equal,
                left: constant("1"),
                right: nested(levels),
            }),
            then: Box::new(constant("1")),
            otherwise: Box::new(constant("1")),
        };

        assert!(nested(24).within_limits(FIELD).is_ok());
        assert!(condition(22).within_limits(FIELD).is_ok());
        for deep in [nested(25), condition(23)] {
            assert!(message(deep.within_limits(FIELD).unwrap_err()).contains("funções demais"));
        }
    }

    #[test]
    fn every_number_of_a_function_counts_in_the_12() {
        for (formula, leaves) in [
            (aggregate(Aggregate::Sum, &["1"; 12]), 12),
            (aggregate(Aggregate::Average, &["1"; 3]), 3),
            (
                choice(Comparator::Less, ["1", "2"], constant("1"), constant("2")),
                4,
            ),
            (if_error(zero_divisor(), constant("0")), 3),
            (Formula::Absolute(Box::new(constant("1"))), 1),
            (round(constant("1"), "2"), 2),
        ] {
            assert_eq!(formula.leaves(), leaves, "{formula:?}");
        }
        assert!(
            aggregate(Aggregate::Largest, &["1"; 13])
                .within_limits(FIELD)
                .is_err()
        );
        assert!(
            round(aggregate(Aggregate::Sum, &["1"; 12]), "2")
                .within_limits(FIELD)
                .is_err()
        );
    }

    #[test]
    fn an_aggregate_of_fewer_than_2_numbers_is_refused_by_its_name() {
        for (function, name) in [
            (Aggregate::Sum, "SOMA"),
            (Aggregate::Average, "MÉDIA"),
            (Aggregate::Smallest, "MÍNIMO"),
            (Aggregate::Largest, "MÁXIMO"),
        ] {
            for args in [vec![], vec![constant("1.2")]] {
                let error = Formula::aggregate(function, args, FIELD).unwrap_err();
                let expected = format!(
                    "{name} precisa de pelo menos dois números, separados por ponto e vírgula."
                );
                assert!(message(error).contains(&expected), "{name}");
            }
        }
    }

    #[test]
    fn the_places_of_a_rounding_are_one_digit_from_0_to_6() {
        for text in ["0", "6"] {
            assert_eq!(Places::parse(text).unwrap().get().to_string(), text);
        }
        for text in ["", "7", "-1", "+1", "02", "2.0", "2,0", "x"] {
            assert_eq!(Places::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_values_of_the_aggregates() {
        use Aggregate::*;
        for (function, args, expected) in [
            (Sum, vec!["1", "2", "3"], Amount::integer(6)),
            (Sum, vec!["0.1", "0.2"], Amount::fraction(3, 10)),
            (Sum, vec!["1"; 12], Amount::integer(12)),
            (Average, vec!["2", "4"], Amount::integer(3)),
            (Average, vec!["1", "0", "0"], Amount::fraction(1, 3)),
            (Average, vec!["-1", "1"], Amount::integer(0)),
            (
                Smallest,
                vec!["2", "-0.000001", "0"],
                Amount::fraction(-1, 1_000_000),
            ),
            (Smallest, vec!["3", "3"], Amount::integer(3)),
            (
                Largest,
                vec!["-2", "-1.5", "-9999999999999"],
                Amount::fraction(-3, 2),
            ),
            (Largest, vec!["0.10", "0.1"], Amount::fraction(1, 10)),
        ] {
            assert_eq!(
                value(&aggregate(function, &args)),
                expected,
                "{function:?} {args:?}"
            );
        }
    }

    #[test]
    fn a_problem_in_any_number_of_an_aggregate_is_the_results() {
        for function in [
            Aggregate::Sum,
            Aggregate::Average,
            Aggregate::Smallest,
            Aggregate::Largest,
        ] {
            for (problem, expected) in [
                (zero_divisor(), ArithmeticError::DivisionByZero),
                (huge(), ArithmeticError::TooLarge),
            ] {
                let formula =
                    Formula::aggregate(function, vec![constant("1"), problem], FIELD).unwrap();
                assert_eq!(value(&formula), Err(expected), "{function:?}");
            }
        }
    }

    #[test]
    fn a_condition_compares_exact_values_and_picks_one_side() {
        use Comparator::*;
        for (comparator, smaller, equal, larger) in [
            (Equal, false, true, false),
            (NotEqual, true, false, true),
            (Less, true, false, false),
            (LessOrEqual, true, true, false),
            (Greater, false, false, true),
            (GreaterOrEqual, false, true, true),
        ] {
            for (sides, holds) in [
                (["1.999999", "2"], smaller),
                (["-0", "0.00"], equal),
                (["-1", "-2"], larger),
            ] {
                let formula = choice(comparator, sides, constant("10"), constant("20"));
                assert_eq!(
                    value(&formula),
                    Amount::integer(if holds { 10 } else { 20 }),
                    "{comparator:?} {sides:?}"
                );
            }
        }
    }

    #[test]
    fn only_the_chosen_side_and_the_condition_are_calculated() {
        for problem in [zero_divisor(), huge()] {
            let expected = value(&problem).unwrap_err();
            let chosen = |sides| choice(Comparator::Less, sides, constant("7"), problem.clone());
            assert_eq!(value(&chosen(["1", "2"])), Amount::integer(7));
            assert_eq!(value(&chosen(["2", "1"])), Err(expected));

            let condition = Formula::If {
                condition: Box::new(Comparison {
                    comparator: Comparator::Equal,
                    left: constant("1"),
                    right: problem,
                }),
                then: Box::new(constant("1")),
                otherwise: Box::new(constant("1")),
            };
            assert_eq!(value(&condition), Err(expected));
        }
    }

    #[test]
    fn the_second_value_replaces_a_division_by_zero_and_nothing_else() {
        for (formula, expected) in [
            (if_error(constant("5"), constant("9")), Amount::integer(5)),
            (if_error(constant("0"), constant("9")), Amount::integer(0)),
            (if_error(zero_divisor(), constant("9")), Amount::integer(9)),
            (if_error(constant("5"), zero_divisor()), Amount::integer(5)),
            (
                if_error(huge(), constant("9")),
                Err(ArithmeticError::TooLarge),
            ),
            (
                if_error(zero_divisor(), zero_divisor()),
                Err(ArithmeticError::DivisionByZero),
            ),
            (
                if_error(if_error(zero_divisor(), zero_divisor()), constant("9")),
                Amount::integer(9),
            ),
        ] {
            assert_eq!(value(&formula), expected, "{formula:?}");
        }
    }

    #[test]
    fn the_sign_is_taken_away_and_the_rounding_is_exact() {
        for (formula, expected) in [
            (
                Formula::Absolute(Box::new(constant("-7"))),
                Amount::integer(7),
            ),
            (
                Formula::Absolute(Box::new(constant("7"))),
                Amount::integer(7),
            ),
            (round(constant("2.345"), "2"), Amount::fraction(235, 100)),
            (round(constant("-2.5"), "0"), Amount::integer(-3)),
            (
                operation(
                    Operator::Multiply,
                    vec![
                        round(
                            operation(Operator::Divide, vec![constant("1"), constant("3")]),
                            "2",
                        ),
                        constant("3"),
                    ],
                ),
                Amount::fraction(99, 100),
            ),
            (
                Formula::Absolute(Box::new(zero_divisor())),
                Err(ArithmeticError::DivisionByZero),
            ),
            (round(huge(), "2"), Err(ArithmeticError::TooLarge)),
        ] {
            assert_eq!(value(&formula), expected, "{formula:?}");
        }
    }

    #[test]
    fn subtraction_and_division_follow_the_order_of_the_args() {
        let formula = operation(
            Operator::Divide,
            vec![
                operation(Operator::Subtract, vec![constant("10"), constant("4")]),
                operation(
                    Operator::Multiply,
                    vec![constant("2"), constant("0.5"), constant("4")],
                ),
            ],
        );

        assert_eq!(value(&formula), Amount::fraction(3, 2));
    }

    #[test]
    fn a_zero_divisor_anywhere_is_a_division_by_zero() {
        let formula = operation(
            Operator::Add,
            vec![
                constant("1"),
                operation(Operator::Divide, vec![constant("1"), constant("0")]),
            ],
        );

        assert_eq!(value(&formula), Err(ArithmeticError::DivisionByZero));
    }

    #[test]
    fn an_absurd_product_is_too_large() {
        let formula = operation(Operator::Multiply, vec![constant("9999999999999"); 8]);

        assert_eq!(value(&formula), Err(ArithmeticError::TooLarge));
    }

    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % limit
        }

        fn constant(&mut self) -> Formula {
            let sign = if self.below(3) == 0 { "-" } else { "" };
            let integer = match self.below(4) {
                0 => 0,
                1 => self.below(10),
                2 => self.below(1_000_000),
                _ => self.below(10_000_000_000_000),
            };
            match self.below(3) {
                0 => constant(&format!("{sign}{integer}")),
                1 => constant(&format!("{sign}{integer}.{:02}", self.below(100))),
                _ => constant(&format!("{sign}{integer}.{:06}", self.below(1_000_000))),
            }
        }

        fn formula(&mut self, leaves: usize) -> Formula {
            if leaves < 2 {
                return self.constant();
            }
            match self.below(9) {
                4 => {
                    let function = [
                        Aggregate::Sum,
                        Aggregate::Average,
                        Aggregate::Smallest,
                        Aggregate::Largest,
                    ][self.below(4) as usize];
                    let left = 1 + self.below(leaves as u64 - 1) as usize;
                    let args = vec![self.formula(left), self.formula(leaves - left)];
                    return Formula::aggregate(function, args, FIELD).unwrap();
                }
                5 if leaves >= 4 => {
                    let comparator = [Comparator::Less, Comparator::Equal, Comparator::Greater]
                        [self.below(3) as usize];
                    return Formula::If {
                        condition: Box::new(Comparison {
                            comparator,
                            left: self.formula(1),
                            right: self.formula(1),
                        }),
                        then: Box::new(self.formula(1)),
                        otherwise: Box::new(self.formula(leaves - 3)),
                    };
                }
                6 => {
                    let value = self.formula(leaves - 1);
                    return if_error(value, self.constant());
                }
                7 => return Formula::Absolute(Box::new(self.formula(leaves - 1))),
                8 => {
                    let places = self.below(7).to_string();
                    return round(self.formula(leaves - 1), &places);
                }
                _ => {}
            }
            let operator = [
                Operator::Add,
                Operator::Subtract,
                Operator::Multiply,
                Operator::Divide,
            ][self.below(4) as usize];
            let left = 1 + self.below(leaves as u64 - 1) as usize;
            let args = vec![self.formula(left), self.formula(leaves - left)];
            operation(operator, args)
        }
    }

    /// Puts figures in every condition, and answers how many there are.
    fn compare_figures(formula: &mut Formula, left: MetricLeaf, right: MetricLeaf) -> usize {
        match formula {
            Formula::Metric(_) | Formula::Constant(_) | Formula::Card(_) => 0,
            Formula::Operation { args, .. } | Formula::Aggregate { args, .. } => args
                .iter_mut()
                .map(|arg| compare_figures(arg, left, right))
                .sum(),
            Formula::If {
                condition,
                then,
                otherwise,
            } => {
                condition.left = Formula::Metric(left);
                condition.right = Formula::Metric(right);
                1 + compare_figures(then, left, right) + compare_figures(otherwise, left, right)
            }
            Formula::IfError { value, fallback } => {
                compare_figures(value, left, right) + compare_figures(fallback, left, right)
            }
            Formula::Absolute(value) | Formula::Round { value, .. } => {
                compare_figures(value, left, right)
            }
        }
    }

    #[test]
    fn a_random_value_of_fixed_numbers_takes_the_other_unit_whatever_its_conditions_compare() {
        let leaf = |metric| MetricLeaf::new(metric, Params::default(), FIELD).unwrap();
        let (money, count) = (leaf(Metric::AccountBalance), leaf(Metric::NegativeCount));
        let unit = |formula: &Formula| {
            formula.unit(&|leaf| match leaf.metric() {
                Metric::AccountBalance => Unit::Brl,
                _ => Unit::Count,
            })
        };
        let mut random = Random(0x2545_F491_4F6C_DD1D);
        let mut with_a_condition = 0;
        for _ in 0..5_000 {
            let mut fixed = random.formula(8);
            for (right, warning) in [(money, vec![]), (count, vec![Unit::Brl, Unit::Count])] {
                let conditions = compare_figures(&mut fixed, money, right);
                let warning = if conditions == 0 { vec![] } else { warning };
                for function in [Aggregate::Smallest, Aggregate::Largest] {
                    let args = vec![fixed.clone(), Formula::Metric(money)];
                    let result = unit(&Formula::aggregate(function, args, FIELD).unwrap());
                    assert_eq!((result.unit, result.mixed), (Unit::Brl, warning.clone()));
                }
                with_a_condition += conditions.min(1);
            }
        }
        assert!(with_a_condition > 500, "{with_a_condition}");
    }

    #[test]
    fn random_formulas_never_panic_and_a_quotient_times_its_divisor_is_the_dividend() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let mut checked = 0;
        for _ in 0..20_000 {
            let left = 1 + random.below(6) as usize;
            let right = 1 + random.below(6) as usize;
            let (a, b) = (random.formula(left), random.formula(right));
            let quotient = operation(Operator::Divide, vec![a.clone(), b.clone()])
                .within_limits(FIELD)
                .unwrap();
            let back = operation(Operator::Multiply, vec![quotient.clone(), b.clone()]);

            let both = vec![a.clone(), b.clone()];
            let extremes = [Aggregate::Smallest, Aggregate::Largest]
                .map(|function| Formula::aggregate(function, both.clone(), FIELD).unwrap());
            if let (Ok(extremes), Ok(sum)) = (
                value(&operation(Operator::Add, extremes.to_vec())),
                value(&operation(Operator::Add, both)),
            ) {
                assert_eq!(extremes, sum);
            }

            if let Ok(amount) = value(&quotient) {
                let _ = amount.rounded(4);
            }
            match (value(&a), value(&back)) {
                (Ok(a), Ok(back)) => {
                    checked += 1;
                    assert_eq!(back, a);
                }
                (_, Err(ArithmeticError::DivisionByZero | ArithmeticError::TooLarge)) => {}
                (Err(error), Ok(_)) => unreachable!("{error:?}"),
            }
        }
        assert!(checked > 5_000, "{checked}");
    }
}
