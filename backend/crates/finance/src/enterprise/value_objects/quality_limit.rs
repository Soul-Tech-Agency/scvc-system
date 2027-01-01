use rust_decimal::Decimal;
use shared_kernel::DomainError;

use crate::enterprise::value_objects::text::{LONG_LENGTH, TextRules};

const MAX_PLACES: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QualityLimitKind {
    Maximum,
    YesNo,
    Text,
}

text_enum!(QualityLimitKind, "limit.kind", "Tipo de item inválido.", {
    Maximum => "maximum",
    YesNo => "yes_no",
    Text => "text",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QualityUnit {
    Percent,
    Celsius,
    Units,
}

text_enum!(QualityUnit, "limit.unit", "Unidade inválida.", {
    Percent => "percent",
    Celsius => "celsius",
    Units => "units",
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QualityLimit {
    Maximum { value: Decimal, unit: QualityUnit },
    YesNo { allowed: bool },
    Text { text: String },
}

#[derive(Debug, Clone, Copy, Default)]
pub struct QualityLimitParts<'a> {
    pub kind: &'a str,
    pub value: Option<Decimal>,
    pub unit: Option<&'a str>,
    pub allowed: Option<bool>,
    pub text: Option<&'a str>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn text_rules(field: &'static str) -> TextRules {
    TextRules {
        field,
        missing: "Informe o texto do item.",
        invalid: "O texto do item tem caracteres inválidos.",
        too_long: "O texto do item deve ter no máximo 10.000 caracteres.",
        max: LONG_LENGTH,
    }
}

fn maximum(
    field: &'static str,
    value: Option<Decimal>,
    unit: Option<&str>,
) -> Result<QualityLimit, DomainError> {
    let value = value
        .ok_or_else(|| invalid(field, "Informe o valor máximo do item."))?
        .normalize();
    let unit = unit
        .ok_or_else(|| invalid(field, "Informe a unidade do valor máximo."))
        .and_then(|unit| {
            QualityUnit::from_text(unit).ok_or_else(|| invalid(field, "Unidade inválida."))
        })?;
    if value < Decimal::ZERO {
        return Err(invalid(field, "O valor máximo não pode ser negativo."));
    }
    if value.scale() > MAX_PLACES {
        return Err(invalid(
            field,
            "Use no máximo 2 casas decimais no valor máximo.",
        ));
    }
    if unit == QualityUnit::Percent && value > Decimal::ONE_HUNDRED {
        return Err(invalid(field, "Uma porcentagem não pode passar de 100."));
    }
    if value >= Decimal::new(100_000, 0) {
        return Err(invalid(field, "O valor máximo deve ser menor que 100.000."));
    }
    Ok(QualityLimit::Maximum { value, unit })
}

impl QualityLimit {
    pub fn new(field: &'static str, parts: QualityLimitParts<'_>) -> Result<Self, DomainError> {
        Self::reading(field, parts, TextRules::required)
    }

    /// Reads a saved item, also one whose text a newer version wrote.
    pub fn restore(field: &'static str, parts: QualityLimitParts<'_>) -> Result<Self, DomainError> {
        Self::reading(field, parts, TextRules::stored_required)
    }

    fn reading(
        field: &'static str,
        parts: QualityLimitParts<'_>,
        read: fn(&TextRules, &str) -> Result<String, DomainError>,
    ) -> Result<Self, DomainError> {
        let kind = QualityLimitKind::from_text(parts.kind)
            .ok_or_else(|| invalid(field, "Tipo de item inválido."))?;
        match kind {
            QualityLimitKind::Maximum => {
                if parts.allowed.is_some() || parts.text.is_some() {
                    return Err(invalid(
                        field,
                        "Um item de valor máximo não tem permitido nem texto.",
                    ));
                }
                maximum(field, parts.value, parts.unit)
            }
            QualityLimitKind::YesNo => {
                if parts.value.is_some() || parts.unit.is_some() || parts.text.is_some() {
                    return Err(invalid(
                        field,
                        "Um item sim/não não tem valor máximo, unidade nem texto.",
                    ));
                }
                let allowed = parts
                    .allowed
                    .ok_or_else(|| invalid(field, "Informe se o item é permitido."))?;
                Ok(Self::YesNo { allowed })
            }
            QualityLimitKind::Text => {
                if parts.value.is_some() || parts.unit.is_some() || parts.allowed.is_some() {
                    return Err(invalid(
                        field,
                        "Um item de texto não tem valor máximo, unidade nem permitido.",
                    ));
                }
                let text = read(&text_rules(field), parts.text.unwrap_or_default())?;
                Ok(Self::Text { text })
            }
        }
    }

    pub fn kind(&self) -> QualityLimitKind {
        match self {
            Self::Maximum { .. } => QualityLimitKind::Maximum,
            Self::YesNo { .. } => QualityLimitKind::YesNo,
            Self::Text { .. } => QualityLimitKind::Text,
        }
    }

    pub fn max_value(&self) -> Option<Decimal> {
        match self {
            Self::Maximum { value, .. } => Some(*value),
            _ => None,
        }
    }

    pub fn unit(&self) -> Option<QualityUnit> {
        match self {
            Self::Maximum { unit, .. } => Some(*unit),
            _ => None,
        }
    }

    pub fn allowed(&self) -> Option<bool> {
        match self {
            Self::YesNo { allowed } => Some(*allowed),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text { text } => Some(text),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn decimal(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    fn maximum_of(value: &str, unit: &str) -> Result<QualityLimit, DomainError> {
        QualityLimit::new(
            "items",
            QualityLimitParts {
                kind: "maximum",
                value: Some(decimal(value)),
                unit: Some(unit),
                ..QualityLimitParts::default()
            },
        )
    }

    fn message_of(result: Result<QualityLimit, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "items");
                message
            }
            other => panic!("expected an invalid item, got {other:?}"),
        }
    }

    mod kinds {
        use super::super::*;

        text_enum_tests!(QualityLimitKind);
    }

    mod units {
        use super::super::*;

        text_enum_tests!(QualityUnit);
    }

    #[test]
    fn a_maximum_keeps_its_value_without_trailing_zeros_and_its_unit() {
        let limit = maximum_of("14.00", "percent").unwrap();

        assert_eq!(limit.kind(), QualityLimitKind::Maximum);
        assert_eq!(limit.max_value().unwrap().to_string(), "14");
        assert_eq!(limit.unit(), Some(QualityUnit::Percent));
        assert_eq!(limit.allowed(), None);
        assert_eq!(limit.text(), None);
    }

    #[test]
    fn a_maximum_of_zero_is_allowed() {
        assert_eq!(
            maximum_of("0", "percent").unwrap().max_value(),
            Some(Decimal::ZERO)
        );
    }

    #[test]
    fn rejects_a_maximum_below_zero() {
        assert_eq!(
            message_of(maximum_of("-0.01", "celsius")),
            "O valor máximo não pode ser negativo."
        );
    }

    #[test]
    fn rejects_a_percentage_above_one_hundred() {
        assert!(maximum_of("100", "percent").is_ok());
        assert_eq!(
            message_of(maximum_of("100.01", "percent")),
            "Uma porcentagem não pode passar de 100."
        );
        assert!(maximum_of("150", "celsius").is_ok());
    }

    #[test]
    fn rejects_more_than_two_decimal_places() {
        assert!(maximum_of("8.250", "percent").is_ok());
        assert_eq!(
            message_of(maximum_of("8.125", "percent")),
            "Use no máximo 2 casas decimais no valor máximo."
        );
    }

    #[test]
    fn rejects_a_maximum_too_large_to_store() {
        assert!(maximum_of("99999.99", "units").is_ok());
        assert_eq!(
            message_of(maximum_of("100000", "units")),
            "O valor máximo deve ser menor que 100.000."
        );
    }

    #[test]
    fn a_maximum_needs_its_value_and_a_known_unit() {
        let without_value = QualityLimit::new(
            "items",
            QualityLimitParts {
                kind: "maximum",
                unit: Some("percent"),
                ..QualityLimitParts::default()
            },
        );
        let without_unit = QualityLimit::new(
            "items",
            QualityLimitParts {
                kind: "maximum",
                value: Some(Decimal::ONE),
                ..QualityLimitParts::default()
            },
        );

        assert_eq!(message_of(without_value), "Informe o valor máximo do item.");
        assert_eq!(
            message_of(without_unit),
            "Informe a unidade do valor máximo."
        );
        assert_eq!(message_of(maximum_of("1", "kg")), "Unidade inválida.");
    }

    #[test]
    fn a_yes_no_item_keeps_whether_it_is_allowed() {
        let limit = QualityLimit::new(
            "items",
            QualityLimitParts {
                kind: "yes_no",
                allowed: Some(false),
                ..QualityLimitParts::default()
            },
        )
        .unwrap();

        assert_eq!(limit, QualityLimit::YesNo { allowed: false });
        assert_eq!(limit.kind(), QualityLimitKind::YesNo);
        assert_eq!(limit.allowed(), Some(false));
    }

    #[test]
    fn a_yes_no_item_needs_its_answer() {
        assert_eq!(
            message_of(QualityLimit::new(
                "items",
                QualityLimitParts {
                    kind: "yes_no",
                    ..QualityLimitParts::default()
                },
            )),
            "Informe se o item é permitido."
        );
    }

    #[test]
    fn a_text_item_keeps_its_text_trimmed() {
        let limit = QualityLimit::new(
            "items",
            QualityLimitParts {
                kind: "text",
                text: Some("  Declarado Intacta "),
                ..QualityLimitParts::default()
            },
        )
        .unwrap();

        assert_eq!(limit.text(), Some("Declarado Intacta"));
        assert_eq!(limit.kind(), QualityLimitKind::Text);
    }

    #[test]
    fn rejects_a_text_item_without_text_with_a_control_character_or_too_long() {
        let text = |value: &str| {
            QualityLimit::new(
                "items",
                QualityLimitParts {
                    kind: "text",
                    text: Some(value),
                    ..QualityLimitParts::default()
                },
            )
        };

        assert_eq!(message_of(text("  ")), "Informe o texto do item.");
        assert_eq!(
            message_of(QualityLimit::new(
                "items",
                QualityLimitParts {
                    kind: "text",
                    ..QualityLimitParts::default()
                },
            )),
            "Informe o texto do item."
        );
        assert_eq!(
            message_of(text("Declarado\nIntacta")),
            "O texto do item tem caracteres inválidos."
        );
        assert!(text(&"a".repeat(10_000)).is_ok());
        assert_eq!(
            message_of(text(&"a".repeat(10_001))),
            "O texto do item deve ter no máximo 10.000 caracteres."
        );
    }

    #[test]
    fn rejects_an_unknown_kind() {
        assert_eq!(
            message_of(QualityLimit::new(
                "items",
                QualityLimitParts {
                    kind: "minimum",
                    value: Some(Decimal::ONE),
                    unit: Some("percent"),
                    ..QualityLimitParts::default()
                },
            )),
            "Tipo de item inválido."
        );
    }

    #[test]
    fn rejects_the_fields_of_another_kind() {
        let mixed = [
            QualityLimitParts {
                kind: "maximum",
                value: Some(Decimal::ONE),
                unit: Some("percent"),
                allowed: Some(true),
                text: None,
            },
            QualityLimitParts {
                kind: "yes_no",
                value: Some(Decimal::ONE),
                allowed: Some(true),
                ..QualityLimitParts::default()
            },
            QualityLimitParts {
                kind: "text",
                unit: Some("percent"),
                text: Some("Declarado Intacta"),
                ..QualityLimitParts::default()
            },
        ];

        for parts in mixed {
            assert!(matches!(
                QualityLimit::new("quality_items", parts),
                Err(DomainError::Invalid {
                    field: "quality_items",
                    ..
                })
            ));
        }
    }

    #[test]
    fn rejects_each_field_that_belongs_to_another_kind() {
        let value = Some(Decimal::ONE);
        let unit = Some("percent");
        let allowed = Some(true);
        let text = Some("Declarado Intacta");
        let cases = [
            ("maximum", value, unit, None, text),
            ("maximum", value, unit, allowed, None),
            ("yes_no", None, unit, allowed, None),
            ("yes_no", value, None, allowed, None),
            ("yes_no", None, None, allowed, text),
            ("text", value, None, None, text),
            ("text", None, unit, None, text),
            ("text", None, None, allowed, text),
        ];

        for (kind, value, unit, allowed, text) in cases {
            let result = QualityLimit::new(
                "items",
                QualityLimitParts {
                    kind,
                    value,
                    unit,
                    allowed,
                    text,
                },
            );

            assert!(
                matches!(result, Err(DomainError::Invalid { field: "items", .. })),
                "{kind} with {value:?} {unit:?} {allowed:?} {text:?} was accepted"
            );
        }
    }

    #[test]
    fn a_maximum_of_exactly_one_hundred_percent_and_a_negative_zero_are_allowed() {
        assert_eq!(
            maximum_of("100.00", "percent").unwrap().max_value(),
            Some(Decimal::ONE_HUNDRED)
        );
        assert_eq!(
            maximum_of("-0.00", "units").unwrap().max_value(),
            Some(Decimal::ZERO)
        );
    }
}
