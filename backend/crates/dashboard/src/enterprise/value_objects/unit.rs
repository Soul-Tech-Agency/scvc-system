use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unit {
    Brl,
    Kilogram,
    Sack,
    Ton,
    Product(Uuid),
    Count,
    BrlPerSack,
    BrlPerKilogram,
    BrlPerTon,
    BrlPerHectare,
    SackPerHectare,
    None,
}

impl Unit {
    pub fn decimals(self) -> u32 {
        match self {
            Self::Kilogram | Self::Count => 0,
            Self::None => 4,
            _ => 2,
        }
    }

    pub fn is_unitless(self) -> bool {
        matches!(self, Self::Count | Self::None)
    }

    fn price(self) -> Option<Self> {
        match self {
            Self::Sack => Some(Self::BrlPerSack),
            Self::Kilogram => Some(Self::BrlPerKilogram),
            Self::Ton => Some(Self::BrlPerTon),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl Operator {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
            Self::Divide => "div",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Add, Self::Subtract, Self::Multiply, Self::Divide]
            .into_iter()
            .find(|operator| operator.as_str() == text)
    }

    pub fn takes(self, args: usize) -> bool {
        match self {
            Self::Add | Self::Multiply => (2..=8).contains(&args),
            Self::Subtract | Self::Divide => args == 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultUnit {
    pub unit: Unit,
    pub mixed: Vec<Unit>,
}

impl ResultUnit {
    pub fn of(unit: Unit) -> Self {
        Self {
            unit,
            mixed: Vec::new(),
        }
    }

    pub fn warned_by(mut self, other: Self) -> Self {
        for unit in other.mixed {
            if !self.mixed.contains(&unit) {
                self.mixed.push(unit);
            }
        }
        self
    }

    pub fn combine(operator: Operator, args: Vec<Self>) -> Self {
        let units: Vec<Unit> = args.iter().map(|arg| arg.unit).collect();
        let unit = match operator {
            Operator::Add | Operator::Subtract => sum(&units),
            Operator::Multiply => product(&units),
            Operator::Divide => quotient(&units),
        };
        let own = if unit.is_none() { units } else { Vec::new() };
        let mut mixed = Vec::new();
        for unit in args.into_iter().flat_map(|arg| arg.mixed).chain(own) {
            if !mixed.contains(&unit) {
                mixed.push(unit);
            }
        }
        Self {
            unit: unit.unwrap_or(Unit::None),
            mixed,
        }
    }
}

fn sum(units: &[Unit]) -> Option<Unit> {
    let first = *units.first()?;
    if units.iter().all(|unit| *unit == first) {
        return Some(first);
    }
    units
        .iter()
        .all(|unit| unit.is_unitless())
        .then_some(Unit::None)
}

fn product(units: &[Unit]) -> Option<Unit> {
    let measured: Vec<Unit> = units
        .iter()
        .copied()
        .filter(|unit| !unit.is_unitless())
        .collect();
    match measured.as_slice() {
        [] if units.contains(&Unit::Count) => Some(Unit::Count),
        [] => Some(Unit::None),
        [unit] => Some(*unit),
        [quantity, price] | [price, quantity] if quantity.price() == Some(*price) => {
            Some(Unit::Brl)
        }
        _ => None,
    }
}

fn quotient(units: &[Unit]) -> Option<Unit> {
    let [dividend, divisor] = units else {
        return None;
    };
    if dividend == divisor {
        return Some(Unit::None);
    }
    if divisor.is_unitless() {
        return Some(*dividend);
    }
    if *dividend == Unit::Brl {
        return divisor.price();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combined(operator: Operator, units: &[Unit]) -> (Unit, Vec<Unit>) {
        let result = ResultUnit::combine(
            operator,
            units.iter().copied().map(ResultUnit::of).collect(),
        );
        (result.unit, result.mixed)
    }

    #[test]
    fn the_units_table_row_by_row() {
        use Operator::*;
        use Unit::*;
        let diesel = Product(Uuid::now_v7());

        for (operator, units, expected) in [
            (Add, vec![Brl, Brl, Brl], Brl),
            (Subtract, vec![Sack, Sack], Sack),
            (Add, vec![diesel, diesel], diesel),
            (Add, vec![Count, None], None),
            (Multiply, vec![Brl, None], Brl),
            (Multiply, vec![None, Sack], Sack),
            (Multiply, vec![Sack, Count], Sack),
            (Multiply, vec![None, None], None),
            (Divide, vec![Brl, None], Brl),
            (Divide, vec![Sack, Count], Sack),
            (Divide, vec![Brl, Sack], BrlPerSack),
            (Divide, vec![Brl, Kilogram], BrlPerKilogram),
            (Divide, vec![Brl, Ton], BrlPerTon),
            (Multiply, vec![Sack, BrlPerSack], Brl),
            (Multiply, vec![BrlPerSack, Sack], Brl),
            (Multiply, vec![Kilogram, BrlPerKilogram], Brl),
            (Multiply, vec![Ton, BrlPerTon], Brl),
            (Multiply, vec![Sack, None, BrlPerSack], Brl),
            (Divide, vec![Brl, Brl], None),
            (Divide, vec![Count, Count], None),
            (Divide, vec![diesel, diesel], None),
        ] {
            assert_eq!(
                combined(operator, &units),
                (expected, vec![]),
                "{operator:?} {units:?}"
            );
        }
    }

    #[test]
    fn any_other_mix_is_unitless_and_names_the_units() {
        use Operator::*;
        use Unit::*;
        let (diesel, urea) = (Product(Uuid::now_v7()), Product(Uuid::now_v7()));

        for (operator, units) in [
            (Add, vec![Brl, Sack]),
            (Subtract, vec![Brl, None]),
            (Add, vec![diesel, urea]),
            (Multiply, vec![Brl, Sack]),
            (Multiply, vec![Kilogram, BrlPerSack]),
            (Divide, vec![Sack, Brl]),
            (Divide, vec![None, Sack]),
            (Divide, vec![Brl, diesel]),
        ] {
            assert_eq!(
                combined(operator, &units),
                (None, units.clone()),
                "{operator:?} {units:?}"
            );
        }
    }

    #[test]
    fn a_warning_inside_a_formula_reaches_its_result() {
        let mixed = ResultUnit::combine(
            Operator::Add,
            vec![ResultUnit::of(Unit::Brl), ResultUnit::of(Unit::Sack)],
        );

        let result =
            ResultUnit::combine(Operator::Multiply, vec![mixed, ResultUnit::of(Unit::Brl)]);

        assert_eq!(result.unit, Unit::Brl);
        assert_eq!(result.mixed, [Unit::Brl, Unit::Sack]);
    }
}
