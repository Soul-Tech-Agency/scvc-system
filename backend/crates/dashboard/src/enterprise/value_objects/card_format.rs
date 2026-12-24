use super::amount::{Amount, ArithmeticError};
use super::unit::Unit;

const PERCENT_DECIMALS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardFormat {
    Auto,
    Number,
    Percent,
    Integer,
}

impl CardFormat {
    pub const ALL: &'static [CardFormat] =
        &[Self::Auto, Self::Number, Self::Percent, Self::Integer];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Number => "number",
            Self::Percent => "percent",
            Self::Integer => "integer",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|format| format.as_str() == text)
    }

    pub fn shown(self, amount: Amount, unit: Unit) -> Result<String, ArithmeticError> {
        match self {
            Self::Auto | Self::Number => amount.rounded(unit.decimals()),
            Self::Integer => amount.rounded(0),
            Self::Percent => amount
                .times(Amount::integer(100)?)?
                .rounded(PERCENT_DECIMALS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(format: CardFormat, numerator: i128, denominator: i128, unit: Unit) -> String {
        format
            .shown(Amount::fraction(numerator, denominator).unwrap(), unit)
            .unwrap()
    }

    #[test]
    fn auto_and_number_round_per_unit() {
        for format in [CardFormat::Auto, CardFormat::Number] {
            assert_eq!(shown(format, 1_234_567, 1000, Unit::Brl), "1234.57");
            assert_eq!(shown(format, 1_234_567, 1000, Unit::Kilogram), "1235");
            assert_eq!(shown(format, 2, 3, Unit::None), "0.6667");
        }
    }

    #[test]
    fn integer_has_no_decimals_on_any_unit() {
        assert_eq!(shown(CardFormat::Integer, 12_850, 100, Unit::Brl), "129");
        assert_eq!(shown(CardFormat::Integer, 14, 10, Unit::Sack), "1");
    }

    #[test]
    fn percent_scales_the_exact_value_and_rounds_once() {
        assert_eq!(shown(CardFormat::Percent, 1, 3, Unit::None), "33.33");
        assert_eq!(shown(CardFormat::Percent, 5, 100_000, Unit::None), "0.01");
        assert_eq!(
            shown(CardFormat::Percent, 49, 1_000_000, Unit::None),
            "0.00"
        );
    }
}
