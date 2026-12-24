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
pub const MAX_DEPTH: usize = 12;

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

choices!(StockOwner { Company => "company", ThirdParties => "third_parties" });
choices!(QuantityUnit { Kilogram => "kg", Sack => "sc", Ton => "t" });
choices!(SeasonChoice { First => "first", Second => "second", Third => "third", Untyped => "none" });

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

    pub fn reads_current_harvest(&self) -> bool {
        self.metric.takes(Param::Harvest)
            && !matches!(self.params.harvest, Some(HarvestChoice::Fixed(_)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Formula {
    Metric(MetricLeaf),
    Constant(Constant),
    Operation {
        operator: Operator,
        args: Vec<Formula>,
    },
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
                "A conta tem uma operação com a quantidade errada de números.",
            ));
        }
        Ok(Self::Operation { operator, args })
    }

    pub fn within_limits(self, field: &'static str) -> Result<Self, DomainError> {
        if self.leaves() > MAX_LEAVES {
            return Err(invalid(field, "A conta tem números demais."));
        }
        if self.depth() > MAX_DEPTH {
            return Err(too_deep(field));
        }
        Ok(self)
    }

    pub fn leaves(&self) -> usize {
        match self {
            Self::Metric(_) | Self::Constant(_) => 1,
            Self::Operation { args, .. } => args.iter().map(Self::leaves).sum(),
        }
    }

    fn depth(&self) -> usize {
        match self {
            Self::Metric(_) | Self::Constant(_) => 1,
            Self::Operation { args, .. } => args
                .iter()
                .map(Self::depth)
                .max()
                .unwrap_or_default()
                .saturating_add(1),
        }
    }

    pub fn metrics(&self) -> Vec<MetricLeaf> {
        match self {
            Self::Metric(leaf) => vec![*leaf],
            Self::Constant(_) => Vec::new(),
            Self::Operation { args, .. } => args.iter().flat_map(Self::metrics).collect(),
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
            Self::Constant(_) => ResultUnit::of(Unit::None),
            Self::Operation { operator, args } => {
                ResultUnit::combine(*operator, args.iter().map(|arg| arg.unit(of)).collect())
            }
        }
    }

    pub fn amount<E: From<ArithmeticError>>(
        &self,
        of: &impl Fn(&MetricLeaf) -> Result<Amount, E>,
    ) -> Result<Amount, E> {
        match self {
            Self::Metric(leaf) => of(leaf),
            Self::Constant(constant) => Ok(constant.amount()),
            Self::Operation { operator, args } => {
                let mut amounts = args.iter().map(|arg| arg.amount(of));
                let first = amounts
                    .next()
                    .unwrap_or(Err(E::from(ArithmeticError::TooLarge)))?;
                amounts.try_fold(first, |total, amount| {
                    let amount = amount?;
                    Ok(match operator {
                        Operator::Add => total.plus(amount),
                        Operator::Subtract => total.minus(amount),
                        Operator::Multiply => total.times(amount),
                        Operator::Divide => total.divided_by(amount),
                    }?)
                })
            }
        }
    }
}

pub fn too_deep(field: &'static str) -> DomainError {
    invalid(field, "A conta tem grupos demais, um dentro do outro.")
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
