use std::collections::BTreeMap;
use std::str::FromStr;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use shared_kernel::PathMessage;

use super::document_validation::{INVALID_VALUE, UNPRINTABLE_TEXT, unprintable_offset};
use crate::enterprise::format;
use crate::enterprise::value_objects::document_definition::{
    DocumentDefinition, FreeField, FreeFieldId, FreeFieldType,
};
use crate::enterprise::value_objects::document_values::FreeValue;
use crate::enterprise::value_objects::template_limits::{DocumentLimits, pt_br_count};

pub const INVALID_DATE: &str = "Data inválida. Use dd/mm/aaaa.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FreeValueInput {
    Null,
    Text(String),
    Integer(i64),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckedFreeValues {
    pub values: BTreeMap<FreeFieldId, FreeValue>,
    pub required_missing: Vec<PathMessage>,
}

pub fn check_free_values(
    definition: &DocumentDefinition,
    inputs: &BTreeMap<String, FreeValueInput>,
    limits: &DocumentLimits,
    covers: &dyn Fn(&str) -> Option<usize>,
) -> Result<CheckedFreeValues, Vec<PathMessage>> {
    let mut errors = Vec::new();
    for key in inputs.keys() {
        let known = FreeFieldId::parse(key)
            .and_then(|id| definition.free_field(&id))
            .is_some();
        if !known {
            errors.push(PathMessage::new(
                format!("free_values.{key}"),
                INVALID_VALUE,
            ));
        }
    }

    let mut checked = CheckedFreeValues::default();
    for field in &definition.free_fields {
        let path = format!("free_values.{}", field.id.as_str());
        let input = inputs
            .get(field.id.as_str())
            .unwrap_or(&FreeValueInput::Null);
        match value_of(field, input, limits, covers) {
            Ok(Some(value)) => {
                checked.values.insert(field.id.clone(), value);
            }
            Ok(None) if field.required => checked
                .required_missing
                .push(PathMessage::new(path, format!("Preencha {}.", field.label))),
            Ok(None) => {}
            Err(message) => errors.push(PathMessage::new(path, message)),
        }
    }

    if errors.is_empty() {
        Ok(checked)
    } else {
        Err(errors)
    }
}

fn value_of(
    field: &FreeField,
    input: &FreeValueInput,
    limits: &DocumentLimits,
    covers: &dyn Fn(&str) -> Option<usize>,
) -> Result<Option<FreeValue>, String> {
    match (field.field_type, input) {
        (_, FreeValueInput::Null) => Ok(None),
        (FreeFieldType::ShortText { max_chars }, FreeValueInput::Text(text)) => {
            text_value(text, max_chars, false, limits, covers)
        }
        (FreeFieldType::LongText { max_chars }, FreeValueInput::Text(text)) => {
            text_value(text, max_chars, true, limits, covers)
        }
        (FreeFieldType::Number { decimals }, FreeValueInput::Text(text)) => {
            number_value(text, decimals, limits).map(Some)
        }
        (FreeFieldType::Money, FreeValueInput::Integer(cents)) => {
            if (0..=limits.money_max_cents).contains(cents) {
                Ok(Some(FreeValue::Money(*cents)))
            } else {
                Err(format!(
                    "Informe um valor entre R$ 0,00 e {}.",
                    format::money(limits.money_max_cents)
                ))
            }
        }
        (FreeFieldType::Date, FreeValueInput::Text(text)) => {
            let date = is_iso_date(text)
                .then(|| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok())
                .flatten();
            date.map(|date| Some(FreeValue::Date(date)))
                .ok_or_else(|| INVALID_DATE.to_string())
        }
        _ => Err(INVALID_VALUE.to_string()),
    }
}

fn is_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

pub fn normalize_line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn text_value(
    raw: &str,
    max_chars: u32,
    line_feeds_allowed: bool,
    limits: &DocumentLimits,
    covers: &dyn Fn(&str) -> Option<usize>,
) -> Result<Option<FreeValue>, String> {
    let text = normalize_line_feeds(raw);
    if text.trim().is_empty() {
        return Ok(None);
    }
    let line_feeds = text.matches('\n').count();
    if line_feeds_allowed && line_feeds > limits.long_text_line_feeds {
        return Err(format!(
            "O texto pode ter no máximo {} quebras de linha.",
            pt_br_count(limits.long_text_line_feeds as u64)
        ));
    }
    if !line_feeds_allowed && line_feeds > 0 {
        return Err(UNPRINTABLE_TEXT.to_string());
    }
    if text
        .split('\n')
        .any(|line| unprintable_offset(line, covers).is_some())
    {
        return Err(UNPRINTABLE_TEXT.to_string());
    }
    if text.chars().count() > max_chars as usize {
        return Err(format!(
            "O texto passa do limite de {} caracteres.",
            pt_br_count(max_chars.into())
        ));
    }
    Ok(Some(FreeValue::Text(text)))
}

fn number_value(text: &str, decimals: u32, limits: &DocumentLimits) -> Result<FreeValue, String> {
    let range_message = || {
        format!(
            "Informe um valor entre {} e {}.",
            pt_br_count(limits.number.min.unsigned_abs()),
            pt_br_count(limits.number.max.unsigned_abs())
        )
    };
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let canonical = {
        let mut parts = unsigned.splitn(2, '.');
        let integer = parts.next().unwrap_or_default();
        let fraction = parts.next();
        !integer.is_empty()
            && integer.chars().all(|character| character.is_ascii_digit())
            && fraction.is_none_or(|fraction| {
                !fraction.is_empty() && fraction.chars().all(|character| character.is_ascii_digit())
            })
    };
    if !canonical {
        return Err(INVALID_VALUE.to_string());
    }
    let (integer, fraction) = text.split_once('.').unwrap_or((text, ""));
    let fraction = fraction.trim_end_matches('0');
    if fraction.len() > decimals as usize {
        return Err(format!("Use no máximo {decimals} casas decimais."));
    }
    let exact = if fraction.is_empty() {
        integer.to_string()
    } else {
        format!("{integer}.{fraction}")
    };
    let value = Decimal::from_str(&exact).map_err(|_| range_message())?;
    if value < Decimal::from(limits.number.min) || value > Decimal::from(limits.number.max) {
        return Err(range_message());
    }
    Ok(FreeValue::Number(value.normalize()))
}

pub fn printed_text(value: &FreeValue, field_type: FreeFieldType) -> String {
    match (value, field_type) {
        (FreeValue::Text(text), _) => text.clone(),
        (FreeValue::Number(number), FreeFieldType::Number { decimals }) => {
            format::decimal(*number, decimals, false)
        }
        (FreeValue::Number(number), _) => format::decimal(*number, 3, false),
        (FreeValue::Money(cents), _) => format::money(*cents),
        (FreeValue::Date(date), _) => format::date(*date),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::template_limits::TemplateLimits;

    const LIMITS: DocumentLimits = TemplateLimits::CURRENT.document;

    fn covered(_: &str) -> Option<usize> {
        None
    }

    fn field(id: &str, label: &str, field_type: FreeFieldType, required: bool) -> FreeField {
        FreeField {
            id: FreeFieldId::parse(id).unwrap(),
            label: label.to_string(),
            field_type,
            required,
        }
    }

    fn definition() -> DocumentDefinition {
        DocumentDefinition {
            free_fields: vec![
                field(
                    "f_produtox",
                    "Produto",
                    FreeFieldType::ShortText { max_chars: 10 },
                    true,
                ),
                field(
                    "f_qtdsacas",
                    "Quantidade (sacas)",
                    FreeFieldType::Number { decimals: 2 },
                    true,
                ),
                field("f_precosca", "Preço por saca", FreeFieldType::Money, false),
                field("f_dataentr", "Data da entrega", FreeFieldType::Date, false),
                field(
                    "f_observac",
                    "Observações",
                    FreeFieldType::LongText { max_chars: 1_000 },
                    false,
                ),
            ],
            ..DocumentDefinition::empty()
        }
    }

    fn inputs(entries: &[(&str, FreeValueInput)]) -> BTreeMap<String, FreeValueInput> {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect()
    }

    fn text(value: &str) -> FreeValueInput {
        FreeValueInput::Text(value.to_string())
    }

    fn refusal(entries: &[(&str, FreeValueInput)]) -> Vec<(String, String)> {
        check_free_values(&definition(), &inputs(entries), &LIMITS, &covered)
            .unwrap_err()
            .into_iter()
            .map(|detail| (detail.path, detail.message))
            .collect()
    }

    fn one(path: &str, message: &str) -> Vec<(String, String)> {
        vec![(path.to_string(), message.to_string())]
    }

    #[test]
    fn accepts_the_ac_72_values() {
        let checked = check_free_values(
            &definition(),
            &inputs(&[
                ("f_produtox", text("Soja")),
                ("f_qtdsacas", text("350.5")),
                ("f_precosca", FreeValueInput::Integer(11_850)),
                ("f_dataentr", text("2026-12-22")),
                ("f_observac", FreeValueInput::Null),
            ]),
            &LIMITS,
            &covered,
        )
        .unwrap();
        assert!(checked.required_missing.is_empty());
        assert_eq!(checked.values.len(), 4);
        let printed: Vec<String> = definition()
            .free_fields
            .iter()
            .filter_map(|field| {
                checked
                    .values
                    .get(&field.id)
                    .map(|value| printed_text(value, field.field_type))
            })
            .collect();
        assert_eq!(printed, ["Soja", "350,5", "R$ 118,50", "22/12/2026"]);
    }

    #[test]
    fn an_empty_required_field_is_listed_and_absent_or_blank_values_are_empty() {
        let checked = check_free_values(
            &definition(),
            &inputs(&[("f_produtox", text("   "))]),
            &LIMITS,
            &covered,
        )
        .unwrap();
        assert!(checked.values.is_empty());
        assert_eq!(
            checked.required_missing,
            [
                PathMessage::new("free_values.f_produtox", "Preencha Produto."),
                PathMessage::new("free_values.f_qtdsacas", "Preencha Quantidade (sacas)."),
            ]
        );
    }

    #[test]
    fn refuses_an_unknown_free_field_id() {
        assert_eq!(
            refusal(&[("f_zzzzzzzz", text("x")), ("nada", text("x"))]),
            [
                (
                    "free_values.f_zzzzzzzz".to_string(),
                    INVALID_VALUE.to_string()
                ),
                ("free_values.nada".to_string(), INVALID_VALUE.to_string()),
            ]
        );
    }

    #[test]
    fn refuses_a_text_over_its_max_chars_counted_in_scalar_values() {
        assert!(
            check_free_values(
                &definition(),
                &inputs(&[("f_produtox", text("ççççççççç😀"))]),
                &LIMITS,
                &covered
            )
            .is_ok()
        );
        assert_eq!(
            refusal(&[("f_produtox", text("abcdefghijk"))]),
            one(
                "free_values.f_produtox",
                "O texto passa do limite de 10 caracteres."
            )
        );
    }

    #[test]
    fn refuses_a_line_feed_in_a_short_text() {
        assert_eq!(
            refusal(&[("f_produtox", text("So\r\nja"))]),
            one("free_values.f_produtox", UNPRINTABLE_TEXT)
        );
    }

    #[test]
    fn a_long_text_keeps_up_to_fifty_line_feeds_normalized_to_lf() {
        let fifty = format!("a{}", "\r\nb".repeat(50));
        let checked = check_free_values(
            &definition(),
            &inputs(&[("f_observac", text(&fifty))]),
            &LIMITS,
            &covered,
        )
        .unwrap();
        let id = FreeFieldId::parse("f_observac").unwrap();
        assert_eq!(
            checked.values.get(&id),
            Some(&FreeValue::Text(format!("a{}", "\nb".repeat(50))))
        );
        let fifty_one = format!("a{}", "\rb".repeat(51));
        assert_eq!(
            refusal(&[("f_observac", text(&fifty_one))]),
            one(
                "free_values.f_observac",
                "O texto pode ter no máximo 50 quebras de linha."
            )
        );
    }

    #[test]
    fn refuses_tabs_invisible_characters_and_characters_the_fonts_cannot_draw() {
        for sample in ["a\tb", "a\u{200B}b", "a\u{2028}b"] {
            assert_eq!(
                refusal(&[("f_observac", text(sample))]),
                one("free_values.f_observac", UNPRINTABLE_TEXT),
                "{sample:?}"
            );
        }
        let emoji = |value: &str| value.chars().position(|character| character == '😀');
        let refused = check_free_values(
            &definition(),
            &inputs(&[("f_observac", text("linha\n😀"))]),
            &LIMITS,
            &emoji,
        )
        .unwrap_err();
        assert_eq!(
            refused,
            [PathMessage::new("free_values.f_observac", UNPRINTABLE_TEXT)]
        );
    }

    #[test]
    fn refuses_a_number_with_more_decimals_than_the_field() {
        assert_eq!(
            refusal(&[("f_qtdsacas", text("1.255"))]),
            one("free_values.f_qtdsacas", "Use no máximo 2 casas decimais.")
        );
        assert!(
            check_free_values(
                &definition(),
                &inputs(&[("f_qtdsacas", text("1.250"))]),
                &LIMITS,
                &covered
            )
            .is_ok()
        );
    }

    #[test]
    fn refuses_a_negative_number_or_one_over_the_system_cap() {
        let message = "Informe um valor entre 0 e 100.000.000.000.";
        assert_eq!(
            refusal(&[("f_qtdsacas", text("-1"))]),
            one("free_values.f_qtdsacas", message)
        );
        assert_eq!(
            refusal(&[("f_qtdsacas", text("100000000000.01"))]),
            one("free_values.f_qtdsacas", message)
        );
        assert!(
            check_free_values(
                &definition(),
                &inputs(&[("f_qtdsacas", text("100000000000"))]),
                &LIMITS,
                &covered
            )
            .is_ok()
        );
    }

    #[test]
    fn refuses_a_number_that_is_not_a_canonical_decimal() {
        for sample in ["1,5", "1.", ".5", "1e3", "abc"] {
            assert_eq!(
                refusal(&[("f_qtdsacas", text(sample))]),
                one("free_values.f_qtdsacas", INVALID_VALUE),
                "{sample}"
            );
        }
        assert_eq!(
            refusal(&[("f_qtdsacas", FreeValueInput::Integer(3))]),
            one("free_values.f_qtdsacas", INVALID_VALUE)
        );
    }

    #[test]
    fn refuses_money_outside_zero_and_the_cap() {
        let message = "Informe um valor entre R$ 0,00 e R$ 100.000.000.000,00.";
        for cents in [-1, 10_000_000_000_001] {
            assert_eq!(
                refusal(&[("f_precosca", FreeValueInput::Integer(cents))]),
                one("free_values.f_precosca", message)
            );
        }
        assert_eq!(
            refusal(&[("f_precosca", text("118.50"))]),
            one("free_values.f_precosca", INVALID_VALUE)
        );
    }

    #[test]
    fn refuses_a_date_not_in_iso_form() {
        for sample in ["22/12/2026", "2026-02-30", "2026-1-2"] {
            assert_eq!(
                refusal(&[("f_dataentr", text(sample))]),
                one("free_values.f_dataentr", INVALID_DATE),
                "{sample}"
            );
        }
    }

    fn accepts(entries: &[(&str, FreeValueInput)]) -> CheckedFreeValues {
        check_free_values(&definition(), &inputs(entries), &LIMITS, &covered).unwrap()
    }

    fn stored(checked: &CheckedFreeValues, id: &str) -> Option<FreeValue> {
        checked
            .values
            .get(&FreeFieldId::parse(id).unwrap())
            .cloned()
    }

    #[test]
    fn a_short_text_of_exactly_max_chars_scalars_passes_for_emoji_and_combining_marks() {
        for exact in ["😀".repeat(10), "e\u{301}".repeat(5), "ç".repeat(10)] {
            assert_eq!(accepts(&[("f_produtox", text(&exact))]).values.len(), 1);
        }
        for over in ["😀".repeat(11), format!("{}a", "e\u{301}".repeat(5))] {
            assert_eq!(
                refusal(&[("f_produtox", text(&over))]),
                one(
                    "free_values.f_produtox",
                    "O texto passa do limite de 10 caracteres."
                )
            );
        }
    }

    #[test]
    fn a_long_text_counts_a_crlf_as_one_scalar_and_one_line_feed() {
        let limited = DocumentDefinition {
            free_fields: vec![field(
                "f_observac",
                "Observações",
                FreeFieldType::LongText { max_chars: 5 },
                false,
            )],
            ..DocumentDefinition::empty()
        };
        let check = |value: &str| {
            check_free_values(
                &limited,
                &inputs(&[("f_observac", text(value))]),
                &LIMITS,
                &covered,
            )
        };
        assert!(check("a\r\nb\r\nc").is_ok());
        assert!(check("a\rb\rc").is_ok());
        assert!(check("a\r\nb\r\ncd").is_err());
    }

    #[test]
    fn a_long_text_with_fifty_crlf_passes_and_fifty_one_is_refused() {
        let fifty = "\r\n".repeat(50) + "x";
        assert!(
            check_free_values(
                &definition(),
                &inputs(&[("f_observac", text(&fifty))]),
                &LIMITS,
                &covered
            )
            .is_ok()
        );
        let fifty_one = "\r\n".repeat(51) + "x";
        assert_eq!(
            refusal(&[("f_observac", text(&fifty_one))]),
            one(
                "free_values.f_observac",
                "O texto pode ter no máximo 50 quebras de linha."
            )
        );
    }

    #[test]
    fn a_long_text_of_only_blanks_and_line_feeds_is_empty() {
        let checked = accepts(&[
            ("f_produtox", text("x")),
            ("f_qtdsacas", text("1")),
            ("f_observac", text(" \r\n \n\r ")),
        ]);
        assert_eq!(stored(&checked, "f_observac"), None);
    }

    #[test]
    fn a_text_is_stored_as_typed_without_trimming() {
        let checked = accepts(&[("f_produtox", text(" Soja ")), ("f_qtdsacas", text("1"))]);
        assert_eq!(
            stored(&checked, "f_produtox"),
            Some(FreeValue::Text(" Soja ".to_string()))
        );
    }

    #[test]
    fn a_text_value_for_a_money_field_and_an_integer_for_a_text_field_are_invalid() {
        assert_eq!(
            refusal(&[
                ("f_produtox", FreeValueInput::Integer(5)),
                ("f_dataentr", FreeValueInput::Integer(5)),
                ("f_observac", FreeValueInput::Other),
            ]),
            [
                ("free_values.f_produtox", INVALID_VALUE),
                ("free_values.f_dataentr", INVALID_VALUE),
                ("free_values.f_observac", INVALID_VALUE),
            ]
            .map(|(path, message)| (path.to_string(), message.to_string()))
        );
    }

    #[test]
    fn money_accepts_zero_and_the_cap_exactly() {
        for cents in [0, 1, 10_000_000_000_000] {
            let checked = accepts(&[
                ("f_produtox", text("x")),
                ("f_qtdsacas", text("1")),
                ("f_precosca", FreeValueInput::Integer(cents)),
            ]);
            assert_eq!(
                stored(&checked, "f_precosca"),
                Some(FreeValue::Money(cents))
            );
        }
        for cents in [i64::MIN, i64::MAX, -1, 10_000_000_000_001] {
            assert_eq!(
                refusal(&[("f_precosca", FreeValueInput::Integer(cents))]).len(),
                1,
                "{cents}"
            );
        }
    }

    #[test]
    fn a_null_money_is_empty_and_a_required_one_is_listed() {
        let mut required = definition();
        required.free_fields[2].required = true;
        let checked = check_free_values(
            &required,
            &inputs(&[("f_produtox", text("x")), ("f_qtdsacas", text("1"))]),
            &LIMITS,
            &covered,
        )
        .unwrap();
        assert_eq!(
            checked.required_missing,
            [PathMessage::new(
                "free_values.f_precosca",
                "Preencha Preço por saca."
            )]
        );
    }

    #[test]
    fn numbers_at_each_boundary() {
        for (sample, kept) in [
            ("0", "0"),
            ("0.00", "0"),
            ("1.5", "1.5"),
            ("1.50", "1.5"),
            ("99999999999.99", "99999999999.99"),
            ("100000000000", "100000000000"),
            ("100000000000.00", "100000000000"),
        ] {
            let checked = accepts(&[("f_produtox", text("x")), ("f_qtdsacas", text(sample))]);
            assert_eq!(
                stored(&checked, "f_qtdsacas"),
                Some(FreeValue::Number(Decimal::from_str(kept).unwrap())),
                "{sample}"
            );
        }
        for sample in ["100000000000.01", "100000000001", "-0.01", "-1"] {
            assert_eq!(
                refusal(&[("f_qtdsacas", text(sample))]),
                one(
                    "free_values.f_qtdsacas",
                    "Informe um valor entre 0 e 100.000.000.000."
                ),
                "{sample}"
            );
        }
    }

    #[test]
    fn the_decimals_of_a_number_field_range_from_zero_to_three() {
        for (decimals, ok, refused) in [
            (0, "12", "12.1"),
            (1, "12.5", "12.55"),
            (3, "12.125", "12.1255"),
        ] {
            let limited = DocumentDefinition {
                free_fields: vec![field(
                    "f_qtdsacas",
                    "Q",
                    FreeFieldType::Number { decimals },
                    false,
                )],
                ..DocumentDefinition::empty()
            };
            let run = |value: &str| {
                check_free_values(
                    &limited,
                    &inputs(&[("f_qtdsacas", text(value))]),
                    &LIMITS,
                    &covered,
                )
            };
            assert!(run(ok).is_ok(), "{ok}");
            assert!(run(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_number_with_more_decimals_than_a_decimal_can_hold_is_never_silently_rounded() {
        let sample = format!("1.{}1", "0".repeat(30));
        assert!(
            check_free_values(
                &definition(),
                &inputs(&[("f_produtox", text("x")), ("f_qtdsacas", text(&sample))]),
                &LIMITS,
                &covered
            )
            .is_err()
        );
    }

    #[test]
    fn numbers_with_signs_spaces_or_separators_are_not_canonical() {
        for sample in ["+5", " 5", "5 ", "1.2.3", "1_000", "--1", "", "-", "٣"] {
            assert_eq!(
                refusal(&[("f_qtdsacas", text(sample))]),
                one("free_values.f_qtdsacas", INVALID_VALUE),
                "{sample:?}"
            );
        }
    }

    #[test]
    fn dates_accept_real_calendar_days_in_the_canonical_form() {
        for sample in ["2026-12-22", "2028-02-29", "2026-01-01", "2026-12-31"] {
            let checked = accepts(&[
                ("f_produtox", text("x")),
                ("f_qtdsacas", text("1")),
                ("f_dataentr", text(sample)),
            ]);
            assert_eq!(checked.values.len(), 3, "{sample}");
        }
        for sample in [
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-12-00",
            "2026-12-32",
            "2026/12/22",
            "20261222",
            "",
        ] {
            assert_eq!(
                refusal(&[("f_dataentr", text(sample))]),
                one("free_values.f_dataentr", INVALID_DATE),
                "{sample:?}"
            );
        }
    }

    #[test]
    fn a_date_that_is_not_zero_padded_iso_is_refused_even_at_ten_characters() {
        let accepted: Vec<&str> = ["2026-1-1 1", "2026-1-12 ", " 2026-1-12", "2026-1-012"]
            .into_iter()
            .filter(|sample| {
                check_free_values(
                    &definition(),
                    &inputs(&[("f_dataentr", text(sample))]),
                    &LIMITS,
                    &covered,
                )
                .is_ok()
            })
            .collect();
        assert_eq!(accepted, Vec::<&str>::new());
    }

    #[test]
    fn an_unknown_id_is_refused_even_when_its_shape_is_valid_and_all_errors_come_together() {
        let all = refusal(&[
            ("f_zzzzzzzz", text("x")),
            ("f_produtox", text(&"a".repeat(11))),
            ("f_qtdsacas", text("abc")),
        ]);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].0, "free_values.f_zzzzzzzz");
    }

    #[test]
    fn every_required_empty_field_is_listed_in_field_order_with_its_label() {
        let mut required = definition();
        for field in &mut required.free_fields {
            field.required = true;
        }
        let checked = check_free_values(&required, &BTreeMap::new(), &LIMITS, &covered).unwrap();
        let labels: Vec<&str> = checked
            .required_missing
            .iter()
            .map(|detail| detail.message.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Preencha Produto.",
                "Preencha Quantidade (sacas).",
                "Preencha Preço por saca.",
                "Preencha Data da entrega.",
                "Preencha Observações.",
            ]
        );
    }

    #[test]
    fn printed_texts_follow_the_adr_formats() {
        use chrono::NaiveDate;
        let number = |decimals| FreeFieldType::Number { decimals };
        assert_eq!(
            printed_text(&FreeValue::Number(Decimal::new(12505, 1)), number(2)),
            "1.250,5"
        );
        assert_eq!(
            printed_text(&FreeValue::Number(Decimal::new(7, 0)), number(0)),
            "7"
        );
        assert_eq!(
            printed_text(&FreeValue::Money(123_456), FreeFieldType::Money),
            "R$ 1.234,56"
        );
        assert_eq!(
            printed_text(
                &FreeValue::Date(NaiveDate::from_ymd_opt(2026, 12, 22).unwrap()),
                FreeFieldType::Date
            ),
            "22/12/2026"
        );
    }

    #[test]
    fn dates_are_exactly_four_two_two_ascii_digits_with_hyphens() {
        for sample in [
            " 2026-1-12",
            "2026-1-12 ",
            "2026-01-1a",
            "2026\u{2013}01\u{2013}12",
            "٢٠٢٦-01-12",
            "2026-01-123",
            "+2026-1-12",
        ] {
            assert_eq!(
                refusal(&[("f_dataentr", text(sample))]),
                one("free_values.f_dataentr", INVALID_DATE),
                "{sample:?}"
            );
        }
        for sample in ["0001-01-01", "9999-12-31", "2026-01-12"] {
            assert!(
                check_free_values(
                    &definition(),
                    &inputs(&[("f_dataentr", text(sample))]),
                    &LIMITS,
                    &covered
                )
                .is_ok(),
                "{sample}"
            );
        }
    }

    #[test]
    fn decimals_are_checked_on_the_text_as_typed_and_trailing_zeros_are_free() {
        let long_zeros = format!("1.5{}", "0".repeat(40));
        let tiny = format!("0.{}1", "0".repeat(40));
        let checked = accepts(&[("f_produtox", text("x")), ("f_qtdsacas", text(&long_zeros))]);
        assert_eq!(
            stored(&checked, "f_qtdsacas"),
            Some(FreeValue::Number(Decimal::from_str("1.5").unwrap()))
        );
        for sample in [tiny.as_str(), "1.001", "1.2301", "0.005"] {
            assert_eq!(
                refusal(&[("f_qtdsacas", text(sample))]),
                one("free_values.f_qtdsacas", "Use no máximo 2 casas decimais."),
                "{sample}"
            );
        }
        for sample in ["1.10", "1.100", "5.000", "0.01", "0.010"] {
            assert!(
                check_free_values(
                    &definition(),
                    &inputs(&[("f_produtox", text("x")), ("f_qtdsacas", text(sample))]),
                    &LIMITS,
                    &covered
                )
                .is_ok(),
                "{sample}"
            );
        }
    }

    #[test]
    fn a_number_over_the_cap_is_a_range_error_and_a_huge_integer_too() {
        let huge = "9".repeat(40);
        for sample in ["100000000000.5", huge.as_str()] {
            let result = refusal(&[("f_qtdsacas", text(sample))]);
            assert_eq!(result.len(), 1, "{sample}");
            assert_eq!(result[0].0, "free_values.f_qtdsacas");
        }
    }
}
