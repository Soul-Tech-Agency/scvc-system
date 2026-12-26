#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use num_rational::Ratio;
use num_traits::{CheckedAdd, CheckedDiv, CheckedMul, CheckedSub, Signed};

const MAGNITUDE_LIMIT: u128 = 1_000_000_000_000_000_000_000_000_000_000_000_000;
const MAX_INTEGER_DIGITS: usize = 13;
const MAX_FRACTION_DIGITS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArithmeticError {
    DivisionByZero,
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Amount(Ratio<i128>);

impl Amount {
    pub fn integer(value: i128) -> Result<Self, ArithmeticError> {
        Self::bounded(Some(Ratio::from_integer(value)))
    }

    pub fn fraction(value: i128, divisor: i128) -> Result<Self, ArithmeticError> {
        Self::integer(value)?.divided_by(Self::integer(divisor)?)
    }

    pub fn plus(self, other: Self) -> Result<Self, ArithmeticError> {
        Self::bounded(self.0.checked_add(&other.0))
    }

    pub fn minus(self, other: Self) -> Result<Self, ArithmeticError> {
        Self::bounded(self.0.checked_sub(&other.0))
    }

    pub fn times(self, other: Self) -> Result<Self, ArithmeticError> {
        Self::bounded(self.0.checked_mul(&other.0))
    }

    pub fn divided_by(self, other: Self) -> Result<Self, ArithmeticError> {
        if *other.0.numer() == 0 {
            return Err(ArithmeticError::DivisionByZero);
        }
        Self::bounded(self.0.checked_div(&other.0))
    }

    pub fn absolute(self) -> Self {
        Self(self.0.abs())
    }

    /// The nearest value with these decimals, half away from zero.
    pub fn rounded_to(self, decimals: u32) -> Result<Self, ArithmeticError> {
        let part = |value: u128| i128::try_from(value).map_err(|_| ArithmeticError::TooLarge);
        let (whole, fraction) = self
            .rounded_parts(decimals)
            .ok_or(ArithmeticError::TooLarge)?;
        let scale = 10_i128
            .checked_pow(decimals)
            .ok_or(ArithmeticError::TooLarge)?;
        let magnitude =
            Self::integer(part(whole)?)?.plus(Self::fraction(part(fraction)?, scale)?)?;
        if self.0.is_negative() {
            return Self::integer(0)?.minus(magnitude);
        }
        Ok(magnitude)
    }

    pub fn rounded(self, decimals: u32) -> Result<String, ArithmeticError> {
        self.rounded_text(decimals).ok_or(ArithmeticError::TooLarge)
    }

    fn bounded(value: Option<Ratio<i128>>) -> Result<Self, ArithmeticError> {
        value
            .filter(|ratio| {
                ratio.numer().unsigned_abs() <= MAGNITUDE_LIMIT
                    && ratio.denom().unsigned_abs() <= MAGNITUDE_LIMIT
            })
            .map(Self)
            .ok_or(ArithmeticError::TooLarge)
    }

    fn rounded_parts(self, decimals: u32) -> Option<(u128, u128)> {
        let divisor = self.0.denom().unsigned_abs();
        let magnitude = self.0.numer().unsigned_abs();
        let mut whole = magnitude.checked_div(divisor)?;
        let mut rest = magnitude.checked_rem(divisor)?;
        let mut fraction: u128 = 0;
        for _ in 0..decimals {
            let shifted = rest.checked_mul(10)?;
            fraction = fraction
                .checked_mul(10)?
                .checked_add(shifted.checked_div(divisor)?)?;
            rest = shifted.checked_rem(divisor)?;
        }
        if rest.checked_mul(2)? >= divisor {
            fraction = fraction.checked_add(1)?;
            if fraction == 10_u128.checked_pow(decimals)? {
                fraction = 0;
                whole = whole.checked_add(1)?;
            }
        }
        Some((whole, fraction))
    }

    fn rounded_text(self, decimals: u32) -> Option<String> {
        let (whole, fraction) = self.rounded_parts(decimals)?;
        let negative = *self.0.numer() < 0 && (whole != 0 || fraction != 0);
        let sign = if negative { "-" } else { "" };
        if decimals == 0 {
            return Some(format!("{sign}{whole}"));
        }
        let width = usize::try_from(decimals).ok()?;
        Some(format!("{sign}{whole}.{fraction:0width$}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constant {
    text: String,
    amount: Amount,
}

impl Constant {
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('-').unwrap_or(text);
        let (integer, fraction) = match digits.split_once('.') {
            Some((_, "")) => return None,
            Some(parts) => parts,
            None => (digits, ""),
        };
        let only_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if integer.is_empty()
            || integer.len() > MAX_INTEGER_DIGITS
            || fraction.len() > MAX_FRACTION_DIGITS
            || !only_digits(integer)
            || !only_digits(fraction)
        {
            return None;
        }
        let scaled: i128 = format!("{integer}{fraction}").parse().ok()?;
        let signed = if text.starts_with('-') {
            scaled.checked_neg()?
        } else {
            scaled
        };
        let scale = 10_i128.checked_pow(u32::try_from(fraction.len()).ok()?)?;
        Some(Self {
            text: text.to_string(),
            amount: Amount::fraction(signed, scale).ok()?,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn amount(&self) -> Amount {
        self.amount
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn whole(value: i128) -> Amount {
        Amount::integer(value).unwrap()
    }

    #[test]
    fn a_third_times_three_is_the_same_value() {
        let value = Amount::fraction(100, 100).unwrap();

        assert_eq!(
            value.divided_by(whole(3)).unwrap().times(whole(3)).unwrap(),
            value
        );
    }

    #[test]
    fn dividing_by_zero_is_an_error_and_never_a_panic() {
        assert_eq!(
            whole(5).divided_by(whole(0)),
            Err(ArithmeticError::DivisionByZero)
        );
        assert_eq!(
            whole(0).divided_by(whole(0)),
            Err(ArithmeticError::DivisionByZero)
        );
        assert_eq!(Amount::fraction(1, 0), Err(ArithmeticError::DivisionByZero));
    }

    #[test]
    fn a_numerator_or_a_denominator_above_the_limit_is_too_large() {
        let limit = 10_i128.pow(36);

        assert!(Amount::integer(limit).is_ok());
        assert!(Amount::integer(-limit).is_ok());
        assert_eq!(Amount::integer(limit + 1), Err(ArithmeticError::TooLarge));
        assert_eq!(Amount::integer(i128::MIN), Err(ArithmeticError::TooLarge));
        assert_eq!(whole(limit).plus(whole(1)), Err(ArithmeticError::TooLarge));
        assert_eq!(
            whole(limit).times(whole(limit)),
            Err(ArithmeticError::TooLarge)
        );
        assert_eq!(
            Amount::fraction(1, limit).unwrap().divided_by(whole(7)),
            Err(ArithmeticError::TooLarge)
        );
    }

    #[test]
    fn rounds_half_away_from_zero_once() {
        for (numerator, denominator, decimals, expected) in [
            (125, 1000, 2, "0.13"),
            (-125, 1000, 2, "-0.13"),
            (124, 1000, 2, "0.12"),
            (999, 1000, 2, "1.00"),
            (5, 10, 0, "1"),
            (-5, 10, 0, "-1"),
            (4, 10, 0, "0"),
            (-4, 1000, 2, "0.00"),
            (2, 3, 4, "0.6667"),
            (18_234_055, 100, 2, "182340.55"),
            (0, 1, 2, "0.00"),
        ] {
            assert_eq!(
                Amount::fraction(numerator, denominator)
                    .unwrap()
                    .rounded(decimals)
                    .unwrap(),
                expected,
                "{numerator}/{denominator} with {decimals}"
            );
        }
    }

    #[test]
    fn rounds_a_value_with_the_largest_parts() {
        let limit = 10_i128.pow(36);

        assert_eq!(
            Amount::fraction(limit - 1, limit)
                .unwrap()
                .rounded(4)
                .unwrap(),
            "1.0000"
        );
        assert_eq!(whole(limit).rounded(2).unwrap(), format!("{limit}.00"));
    }

    #[test]
    fn rounds_to_a_value_half_away_from_zero() {
        let limit = 10_i128.pow(36);
        for ((numerator, denominator), decimals, expected) in [
            ((2345, 1000), 2, Amount::fraction(235, 100)),
            ((-2345, 1000), 2, Amount::fraction(-235, 100)),
            ((-2344, 1000), 2, Amount::fraction(-234, 100)),
            ((1, 3), 6, Amount::fraction(333_333, 1_000_000)),
            ((-4, 10), 0, Amount::integer(0)),
            ((5, 10), 0, Amount::integer(1)),
            ((999_999, 1_000_000), 5, Amount::integer(1)),
            ((7, 1), 6, Amount::integer(7)),
            ((limit, 1), 6, Amount::integer(limit)),
            ((-limit, 1), 0, Amount::integer(-limit)),
            ((limit - 1, limit), 6, Amount::integer(1)),
            ((limit, 3), 6, Err(ArithmeticError::TooLarge)),
        ] {
            assert_eq!(
                Amount::fraction(numerator, denominator)
                    .unwrap()
                    .rounded_to(decimals),
                expected,
                "{numerator}/{denominator} with {decimals}"
            );
        }
    }

    #[test]
    fn values_with_the_largest_parts_are_compared_exactly() {
        let limit = 10_i128.pow(36);
        let below_one = Amount::fraction(limit - 2, limit - 1).unwrap();
        let nearer_one = Amount::fraction(limit - 1, limit).unwrap();

        assert!(below_one < nearer_one);
        assert!(nearer_one < whole(1));
        assert!(whole(-limit) < below_one);
        assert!(Amount::fraction(1, 3).unwrap() > Amount::fraction(333_333, 1_000_000).unwrap());
        assert_eq!(Amount::fraction(2, 4), Amount::fraction(1, 2));
        assert_eq!(whole(-limit).absolute(), whole(limit));
    }

    #[test]
    fn a_constant_has_up_to_13_integer_digits_and_6_decimals() {
        for text in ["0", "-1", "0.10", "9999999999999.999999", "-0.000001"] {
            assert_eq!(Constant::parse(text).unwrap().text(), text);
        }
        assert_eq!(
            Constant::parse("-0.10").unwrap().amount(),
            Amount::fraction(-1, 10).unwrap()
        );
    }

    #[test]
    fn refuses_a_constant_out_of_the_pattern() {
        for text in [
            "",
            "-",
            "+1",
            "1.",
            ".5",
            "1,5",
            "1e3",
            "--1",
            " 1",
            "1.2.3",
            "10000000000000",
            "0.0000001",
            "\u{0661}",
        ] {
            assert_eq!(Constant::parse(text), None, "{text}");
        }
    }
}
