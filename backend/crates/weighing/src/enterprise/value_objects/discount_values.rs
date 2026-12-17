use rust_decimal::Decimal;
use shared_kernel::DomainError;

use crate::enterprise::value_objects::weights::{discounts_above_net_weight, kilograms};

const MAX_SCALE: u32 = 3;

macro_rules! weight_fields {
    ($($index:literal)*) => {
        [$(concat!("discounts.", $index, ".weight_kg")),*]
    };
}

const WEIGHT_FIELDS: [&str; 32] = weight_fields!(
    0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31
);

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn weight_field(index: usize) -> &'static str {
    WEIGHT_FIELDS
        .get(index)
        .copied()
        .unwrap_or("discounts.weight_kg")
}

pub const DISCOUNT_UNIT_MAX_CHARS: usize = 10;

pub fn breaks_line(character: char) -> bool {
    character.is_control() || matches!(character, '\u{2028}' | '\u{2029}')
}

pub fn discount_unit(input: Option<&str>) -> Result<Option<String>, DomainError> {
    let Some(unit) = input.map(str::trim).filter(|unit| !unit.is_empty()) else {
        return Ok(None);
    };
    if unit.chars().any(breaks_line) {
        return Err(invalid(
            "unit",
            "A unidade não pode ter quebra de linha nem caracteres de controle.",
        ));
    }
    if unit.chars().count() > DISCOUNT_UNIT_MAX_CHARS {
        return Err(invalid("unit", "Use no máximo 10 caracteres."));
    }
    Ok(Some(unit.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiscountWeight(i64);

impl DiscountWeight {
    pub fn from_kg(value: Decimal, field: &'static str) -> Result<Self, DomainError> {
        let value = value.normalize();
        if value.is_sign_negative() && !value.is_zero() {
            return Err(invalid(field, "O peso descontado não pode ser negativo."));
        }
        if value.scale() > MAX_SCALE {
            return Err(invalid(
                field,
                "O peso descontado deve ter no máximo 3 casas decimais.",
            ));
        }
        if value > Decimal::from(i32::MAX) {
            return Err(discounts_above_net_weight());
        }
        let grams = i64::try_from(value.abs() * Decimal::ONE_THOUSAND)
            .map_err(|_| discounts_above_net_weight())?;
        Ok(Self(grams))
    }

    pub fn from_grams(grams: i64) -> Result<Self, DomainError> {
        if grams < 0 {
            return Err(invalid(
                "discounts.weight_kg",
                "O peso descontado não pode ser negativo.",
            ));
        }
        Ok(Self(grams))
    }

    pub fn grams(&self) -> i64 {
        self.0
    }

    pub fn kg(&self) -> Decimal {
        kilograms(self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MeasuredValue(Decimal);

impl MeasuredValue {
    const FIELD: &'static str = "discounts.measured_value";

    pub fn new(value: Decimal) -> Result<Self, DomainError> {
        let value = value.normalize();
        if value.is_sign_negative() && !value.is_zero() {
            return Err(invalid(
                Self::FIELD,
                "O resultado da análise deve ser maior ou igual a zero.",
            ));
        }
        if value.scale() > MAX_SCALE {
            return Err(invalid(
                Self::FIELD,
                "O resultado da análise deve ter no máximo 3 casas decimais.",
            ));
        }
        if value >= Decimal::from(1_000_000) {
            return Err(invalid(
                Self::FIELD,
                "O resultado da análise deve ser menor que 1.000.000.",
            ));
        }
        Ok(Self(value.abs()))
    }

    pub fn value(&self) -> Decimal {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiscountPercentage(Decimal);

impl DiscountPercentage {
    const FIELD: &'static str = "discounts.discount_percentage";

    pub fn new(value: Decimal) -> Result<Self, DomainError> {
        let value = value.normalize();
        if (value.is_sign_negative() && !value.is_zero()) || value > Decimal::ONE_HUNDRED {
            return Err(invalid(
                Self::FIELD,
                "O percentual de desconto deve estar entre 0 e 100.",
            ));
        }
        if value.scale() > MAX_SCALE {
            return Err(invalid(
                Self::FIELD,
                "O percentual de desconto deve ter no máximo 3 casas decimais.",
            ));
        }
        Ok(Self(value.abs()))
    }

    pub fn value(&self) -> Decimal {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn decimal(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    #[test]
    fn a_measured_value_is_kept_without_trailing_zeros() {
        assert_eq!(
            MeasuredValue::new(decimal("18.000")).unwrap().value(),
            decimal("18")
        );
        assert_eq!(
            MeasuredValue::new(decimal("18.000")).unwrap(),
            MeasuredValue::new(decimal("18")).unwrap()
        );
    }

    #[test]
    fn a_measured_value_is_zero_or_more_with_up_to_three_decimals() {
        assert!(MeasuredValue::new(decimal("0")).is_ok());
        assert!(MeasuredValue::new(decimal("999999.999")).is_ok());
        for value in ["-0.001", "1.0001", "1000000"] {
            assert!(
                matches!(
                    MeasuredValue::new(decimal(value)),
                    Err(DomainError::Invalid {
                        field: "discounts.measured_value",
                        ..
                    })
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn a_discount_weight_keeps_its_grams_exactly() {
        let half = DiscountWeight::from_kg(decimal("857.5"), weight_field(0)).unwrap();
        let grams = DiscountWeight::from_kg(decimal("728.875"), weight_field(0)).unwrap();

        assert_eq!(half.grams(), 857_500);
        assert_eq!(half.kg().to_string(), "857.5");
        assert_eq!(grams.grams(), 728_875);
        assert_eq!(grams.kg().to_string(), "728.875");
    }

    #[test]
    fn a_whole_discount_weight_is_kept_without_a_decimal_point() {
        for text in ["857", "857.000", "857.0"] {
            let weight = DiscountWeight::from_kg(decimal(text), weight_field(0)).unwrap();

            assert_eq!(weight.grams(), 857_000, "{text}");
            assert_eq!(weight.kg().to_string(), "857", "{text}");
        }
        assert_eq!(
            DiscountWeight::from_kg(decimal("-0.000"), weight_field(0))
                .unwrap()
                .kg()
                .to_string(),
            "0"
        );
    }

    #[test]
    fn a_discount_weight_with_more_than_three_decimals_or_negative_is_invalid_on_its_index() {
        for (text, index, field) in [
            ("857.55555", 0, "discounts.0.weight_kg"),
            ("857.0001", 2, "discounts.2.weight_kg"),
            ("-1", 0, "discounts.0.weight_kg"),
            ("-0.001", 31, "discounts.31.weight_kg"),
            ("-1", 32, "discounts.weight_kg"),
        ] {
            assert!(
                matches!(
                    DiscountWeight::from_kg(decimal(text), weight_field(index)),
                    Err(DomainError::Invalid { field: actual, .. }) if actual == field
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn a_discount_weight_beyond_any_net_weight_is_refused_as_discounts_above_the_net_weight() {
        assert!(DiscountWeight::from_kg(Decimal::from(i32::MAX), weight_field(0)).is_ok());
        assert!(matches!(
            DiscountWeight::from_kg(Decimal::MAX, weight_field(0)),
            Err(DomainError::Invalid {
                field: "discounts",
                ..
            })
        ));
    }

    #[test]
    fn a_stored_weight_in_grams_is_never_negative() {
        assert_eq!(
            DiscountWeight::from_grams(857_500).unwrap().grams(),
            857_500
        );
        assert!(DiscountWeight::from_grams(-1).is_err());
    }

    #[test]
    fn a_percentage_is_between_zero_and_one_hundred_with_up_to_three_decimals() {
        assert!(DiscountPercentage::new(decimal("0")).is_ok());
        assert!(DiscountPercentage::new(decimal("100.000")).is_ok());
        assert!(DiscountPercentage::new(decimal("3.125")).is_ok());
        for value in ["-1", "100.001", "2.0005"] {
            assert!(
                matches!(
                    DiscountPercentage::new(decimal(value)),
                    Err(DomainError::Invalid {
                        field: "discounts.discount_percentage",
                        ..
                    })
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn a_unit_is_trimmed_up_to_10_characters_and_blank_is_none() {
        assert_eq!(discount_unit(Some(" % ")).unwrap().as_deref(), Some("%"));
        assert_eq!(discount_unit(Some("   ")).unwrap(), None);
        assert_eq!(discount_unit(None).unwrap(), None);
        let ten = "µ".repeat(DISCOUNT_UNIT_MAX_CHARS);
        assert_eq!(discount_unit(Some(&ten)).unwrap(), Some(ten.clone()));
        assert!(matches!(
            discount_unit(Some(&format!("{ten}a"))),
            Err(DomainError::Invalid { field: "unit", message }) if message == "Use no máximo 10 caracteres."
        ));
        assert!(matches!(
            discount_unit(Some("g/\nL")),
            Err(DomainError::Invalid { field: "unit", message })
                if message == "A unidade não pode ter quebra de linha nem caracteres de controle."
        ));
        assert!(matches!(
            discount_unit(Some("g\u{2028}L")),
            Err(DomainError::Invalid { field: "unit", message })
                if message == "A unidade não pode ter quebra de linha nem caracteres de controle."
        ));
    }
}
