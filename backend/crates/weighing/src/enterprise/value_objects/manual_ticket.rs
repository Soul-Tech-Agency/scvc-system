use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use uuid::Uuid;

use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::breaks_line;
use crate::enterprise::value_objects::plate::Plate;

pub const MANUAL_REASON_OTHER_MIN_CHARS: usize = 10;
pub const MANUAL_REASON_OTHER_MAX_CHARS: usize = 200;
pub const MANUAL_GROSS_CONFIRM_FROM_KG: i32 = 60_000;
pub const MANUAL_GROSS_MAX_KG: i32 = 100_000;
pub const MANUAL_MAX_TRAILER_PLATES: usize = 5;
const MANUAL_MAX_TRAILER_PLATE_ENTRIES: usize = 20;
pub const MANUAL_OWN_STOCK_CODE: &str = "own_stock";
pub const WEIGHT_CONFIRMATION_REQUIRED: &str = "weight_confirmation_required";
pub const MANUAL_DISCOUNT_KIND_NAME_MIN_CHARS: usize = 3;
pub const MANUAL_DISCOUNT_KIND_NAME_MAX_CHARS: usize = 60;
pub const MANUAL_DISCOUNT_KIND_NAME_NEEDS_ALNUM: &str = "Use pelo menos uma letra ou um número.";
const SOURCE_DOCUMENT_MAX_CHARS: usize = 60;
const NUMBER_PREFIX: &str = "M-";

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManualReason {
    ScaleDown,
    OtherScale,
    PaperTicket,
    Other(String),
}

impl ManualReason {
    pub fn parse(code: Option<&str>, text: Option<&str>) -> Result<Self, DomainError> {
        let text = text.map(str::trim).filter(|text| !text.is_empty());
        let reason = match code.map(str::trim) {
            None | Some("") => return Err(invalid("reason", "Escolha o motivo.")),
            Some("scale_down") => Self::ScaleDown,
            Some("other_scale") => Self::OtherScale,
            Some("paper_ticket") => Self::PaperTicket,
            Some("other") => return Self::other(text),
            Some(_) => return Err(invalid("reason", "Motivo inválido.")),
        };
        if text.is_some() {
            return Err(invalid("reason_text", "Só o motivo \"Outro\" tem texto."));
        }
        Ok(reason)
    }

    fn other(text: Option<&str>) -> Result<Self, DomainError> {
        let Some(text) = text else {
            return Err(invalid("reason_text", "Explique o motivo."));
        };
        if text.chars().any(char::is_control) {
            return Err(invalid(
                "reason_text",
                "O motivo não pode ter quebra de linha nem caracteres de controle.",
            ));
        }
        let count = text.chars().count();
        if count < MANUAL_REASON_OTHER_MIN_CHARS {
            return Err(invalid("reason_text", "Use pelo menos 10 caracteres."));
        }
        if count > MANUAL_REASON_OTHER_MAX_CHARS {
            return Err(invalid("reason_text", "Use no máximo 200 caracteres."));
        }
        Ok(Self::Other(text.to_string()))
    }

    pub fn restore(code: &str, text: Option<String>) -> Result<Self, DomainError> {
        match (code, text) {
            ("scale_down", None) => Ok(Self::ScaleDown),
            ("other_scale", None) => Ok(Self::OtherScale),
            ("paper_ticket", None) => Ok(Self::PaperTicket),
            ("other", Some(text)) => Ok(Self::Other(text)),
            _ => Err(invalid("reason", "Motivo inválido.")),
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::ScaleDown => "scale_down",
            Self::OtherScale => "other_scale",
            Self::PaperTicket => "paper_ticket",
            Self::Other(_) => "other",
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Other(text) => Some(text),
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::ScaleDown => "Balança fora do ar".to_string(),
            Self::OtherScale => "Pesado em outra balança".to_string(),
            Self::PaperTicket => "Ticket antigo em papel".to_string(),
            Self::Other(text) => format!("Outro: {text}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDocument {
    text: String,
    key: String,
}

impl SourceDocument {
    pub fn key_of(input: &str) -> String {
        input
            .nfd()
            .flat_map(char::to_lowercase)
            .filter(|character| !is_combining_mark(*character))
            .filter(|character| character.is_alphanumeric())
            .collect()
    }

    pub fn parse(input: Option<&str>) -> Result<Option<Self>, DomainError> {
        let Some(text) = input.map(str::trim).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        if text.chars().any(char::is_control) {
            return Err(invalid(
                "source_document",
                "O número do documento tem caracteres inválidos.",
            ));
        }
        if text.chars().count() > SOURCE_DOCUMENT_MAX_CHARS {
            return Err(invalid("source_document", "Use no máximo 60 caracteres."));
        }
        let key = Self::key_of(text);
        if key.is_empty() {
            return Err(invalid(
                "source_document",
                "Informe o número do documento com letras ou números.",
            ));
        }
        Ok(Some(Self {
            text: text.to_string(),
            key,
        }))
    }

    pub fn restore(text: String, key: String) -> Self {
        Self { text, key }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualTicketData {
    pub number: i64,
    pub reason: ManualReason,
    pub source_document: Option<SourceDocument>,
    pub created_by_user_id: Uuid,
    pub via_assistant: bool,
}

impl ManualTicketData {
    pub fn code(&self) -> String {
        manual_code(self.number)
    }
}

pub fn manual_code(number: i64) -> String {
    format!("{NUMBER_PREFIX}{number}")
}

pub fn manual_number(search: &str) -> Option<i64> {
    let digits = search.trim();
    let digits = digits
        .strip_prefix(NUMBER_PREFIX)
        .or_else(|| digits.strip_prefix("m-"))
        .unwrap_or(digits);
    if digits.is_empty() || !digits.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|number: &i64| *number > 0)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TicketOrigin {
    #[default]
    Scale,
    Manual(Box<ManualTicketData>),
}

impl TicketOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Scale => "scale",
            Self::Manual(_) => "manual",
        }
    }

    pub fn manual(&self) -> Option<&ManualTicketData> {
        match self {
            Self::Scale => None,
            Self::Manual(data) => Some(data),
        }
    }
}

pub fn check_manual_gross(gross_weight_kg: i32) -> Result<(), DomainError> {
    if gross_weight_kg > MANUAL_GROSS_MAX_KG {
        return Err(invalid(
            "gross_weight_kg",
            "O peso bruto não pode passar de 100.000 kg.",
        ));
    }
    Ok(())
}

pub fn needs_weight_confirmation(gross_weight_kg: i32, weight_confirmed: bool) -> bool {
    gross_weight_kg >= MANUAL_GROSS_CONFIRM_FROM_KG && !weight_confirmed
}

pub const WEIGHT_CONFIRMATION_MESSAGE: &str = "Confirme o peso bruto: é de 60.000 kg ou mais.";

pub fn check_not_future(
    field: &'static str,
    at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<(), DomainError> {
    if at > now {
        return Err(invalid(
            field,
            "A data da pesagem não pode ser depois de agora.",
        ));
    }
    Ok(())
}

pub fn manual_trailer_plates(inputs: &[String]) -> Result<Vec<Plate>, DomainError> {
    if inputs.len() > MANUAL_MAX_TRAILER_PLATE_ENTRIES {
        return Err(too_many_plates());
    }
    let plates: Vec<Plate> = inputs
        .iter()
        .map(|input| Plate::parse("trailer_plates", input))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    if plates.len() > MANUAL_MAX_TRAILER_PLATES {
        return Err(too_many_plates());
    }
    Ok(plates)
}

fn too_many_plates() -> DomainError {
    invalid("trailer_plates", "Informe no máximo 5 placas da carreta.")
}

pub fn check_manual_discounts(direction: Direction, count: usize) -> Result<(), DomainError> {
    if direction == Direction::Outbound && count > 0 {
        return Err(invalid("discounts", "Ticket de saída não tem desconto."));
    }
    Ok(())
}

pub fn manual_discount_kind_name(input: &str) -> Result<String, DomainError> {
    let name = input.trim();
    if name.is_empty() {
        return Err(invalid("name", "Informe o nome do tipo de desconto."));
    }
    if name.chars().any(breaks_line) {
        return Err(invalid(
            "name",
            "O nome não pode ter quebra de linha nem caracteres de controle.",
        ));
    }
    let length = name.chars().count();
    if length < MANUAL_DISCOUNT_KIND_NAME_MIN_CHARS {
        return Err(invalid("name", "Use pelo menos 3 caracteres."));
    }
    if length > MANUAL_DISCOUNT_KIND_NAME_MAX_CHARS {
        return Err(invalid("name", "Use no máximo 60 caracteres."));
    }
    if !name.chars().any(char::is_alphanumeric) {
        return Err(invalid("name", MANUAL_DISCOUNT_KIND_NAME_NEEDS_ALNUM));
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    fn field_of(error: DomainError) -> (&'static str, String) {
        match error {
            DomainError::Invalid { field, message } => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn the_gross_weight_is_capped_at_100_tonnes_inclusive() {
        assert!(check_manual_gross(MANUAL_GROSS_MAX_KG).is_ok());
        assert_eq!(
            field_of(check_manual_gross(MANUAL_GROSS_MAX_KG + 1).unwrap_err()),
            (
                "gross_weight_kg",
                "O peso bruto não pode passar de 100.000 kg.".to_string()
            )
        );
    }

    #[test]
    fn the_confirmation_is_needed_from_60_tonnes_inclusive() {
        assert!(!needs_weight_confirmation(
            MANUAL_GROSS_CONFIRM_FROM_KG - 1,
            false
        ));
        assert!(needs_weight_confirmation(
            MANUAL_GROSS_CONFIRM_FROM_KG,
            false
        ));
        assert!(!needs_weight_confirmation(
            MANUAL_GROSS_CONFIRM_FROM_KG,
            true
        ));
    }

    #[test]
    fn a_weighing_one_second_in_the_future_is_invalid() {
        let now = Utc::now();
        assert!(check_not_future("second_weighing_at", now, now).is_ok());
        assert_eq!(
            field_of(
                check_not_future("second_weighing_at", now + Duration::seconds(1), now)
                    .unwrap_err()
            ),
            (
                "second_weighing_at",
                "A data da pesagem não pode ser depois de agora.".to_string()
            )
        );
    }

    #[test]
    fn each_reason_code_is_read_and_kept() {
        for (code, reason) in [
            ("scale_down", ManualReason::ScaleDown),
            ("other_scale", ManualReason::OtherScale),
            ("paper_ticket", ManualReason::PaperTicket),
        ] {
            let parsed = ManualReason::parse(Some(code), None).unwrap();
            assert_eq!(parsed, reason);
            assert_eq!(parsed.code(), code);
            assert_eq!(ManualReason::restore(code, None).unwrap(), reason);
        }
        assert_eq!(
            ManualReason::parse(Some("other"), Some("Balança quebrada"))
                .unwrap()
                .code(),
            "other"
        );
    }

    #[test]
    fn a_missing_or_unknown_reason_is_invalid_on_reason() {
        assert_eq!(
            field_of(ManualReason::parse(None, None).unwrap_err()),
            ("reason", "Escolha o motivo.".to_string())
        );
        assert_eq!(
            field_of(ManualReason::parse(Some("broken"), None).unwrap_err()).0,
            "reason"
        );
    }

    #[test]
    fn the_other_text_has_from_10_to_200_characters() {
        let short = "a".repeat(MANUAL_REASON_OTHER_MIN_CHARS - 1);
        let long = "a".repeat(MANUAL_REASON_OTHER_MAX_CHARS + 1);
        assert_eq!(
            field_of(ManualReason::parse(Some("other"), Some(&short)).unwrap_err()),
            ("reason_text", "Use pelo menos 10 caracteres.".to_string())
        );
        assert_eq!(
            field_of(ManualReason::parse(Some("other"), Some(&long)).unwrap_err()),
            ("reason_text", "Use no máximo 200 caracteres.".to_string())
        );
        for length in [MANUAL_REASON_OTHER_MIN_CHARS, MANUAL_REASON_OTHER_MAX_CHARS] {
            let text = "a".repeat(length);
            assert_eq!(
                ManualReason::parse(Some("other"), Some(&text)).unwrap(),
                ManualReason::Other(text)
            );
        }
    }

    #[test]
    fn the_other_text_is_counted_after_trimming_and_in_characters() {
        let padded = format!("   {}   ", "a".repeat(MANUAL_REASON_OTHER_MIN_CHARS));
        assert_eq!(
            ManualReason::parse(Some("other"), Some(&padded)).unwrap(),
            ManualReason::Other("a".repeat(MANUAL_REASON_OTHER_MIN_CHARS))
        );
        let accented = "ç".repeat(MANUAL_REASON_OTHER_MIN_CHARS);
        assert!(accented.len() > MANUAL_REASON_OTHER_MIN_CHARS);
        assert!(ManualReason::parse(Some("other"), Some(&accented)).is_ok());
        let accented_max = "ã".repeat(MANUAL_REASON_OTHER_MAX_CHARS);
        assert!(ManualReason::parse(Some("other"), Some(&accented_max)).is_ok());
    }

    #[test]
    fn the_other_text_is_required_and_refuses_line_breaks_and_control_characters() {
        assert_eq!(
            field_of(ManualReason::parse(Some("other"), None).unwrap_err()),
            ("reason_text", "Explique o motivo.".to_string())
        );
        assert_eq!(
            field_of(ManualReason::parse(Some("other"), Some("   ")).unwrap_err()),
            ("reason_text", "Explique o motivo.".to_string())
        );
        for text in [
            "Balança da\nmatriz",
            "Balança\tda matriz",
            "Balança\u{7}matriz",
        ] {
            assert_eq!(
                field_of(ManualReason::parse(Some("other"), Some(text)).unwrap_err()),
                (
                    "reason_text",
                    "O motivo não pode ter quebra de linha nem caracteres de controle.".to_string()
                )
            );
        }
    }

    #[test]
    fn a_text_with_another_reason_is_invalid_on_reason_text() {
        assert_eq!(
            field_of(
                ManualReason::parse(Some("paper_ticket"), Some("Ticket de papel antigo"))
                    .unwrap_err()
            )
            .0,
            "reason_text"
        );
    }

    #[test]
    fn a_source_document_is_trimmed_and_keyed_by_its_letters_and_digits() {
        let document = SourceDocument::parse(Some("  Doc 000.123/Á "))
            .unwrap()
            .unwrap();
        assert_eq!(document.text(), "Doc 000.123/Á");
        assert_eq!(document.key(), "doc000123a");
        assert_eq!(SourceDocument::parse(Some("   ")).unwrap(), None);
        assert_eq!(SourceDocument::parse(None).unwrap(), None);
    }

    #[test]
    fn a_source_document_has_at_most_60_characters_and_no_control_character() {
        assert!(SourceDocument::parse(Some(&"1".repeat(60))).is_ok());
        assert!(SourceDocument::parse(Some(&format!("  {}  ", "1".repeat(60)))).is_ok());
        assert_eq!(
            field_of(SourceDocument::parse(Some(&"1".repeat(61))).unwrap_err()),
            (
                "source_document",
                "Use no máximo 60 caracteres.".to_string()
            )
        );
        assert_eq!(
            field_of(SourceDocument::parse(Some(&"é".repeat(61))).unwrap_err()).0,
            "source_document"
        );
        assert_eq!(
            field_of(SourceDocument::parse(Some("12\n34")).unwrap_err()).0,
            "source_document"
        );
    }

    #[test]
    fn a_source_document_without_letters_or_digits_is_invalid() {
        for input in ["--/--", "   ."] {
            assert_eq!(
                field_of(SourceDocument::parse(Some(input)).unwrap_err()),
                (
                    "source_document",
                    "Informe o número do documento com letras ou números.".to_string()
                )
            );
        }
    }

    #[test]
    fn five_trailer_plates_are_accepted_and_a_sixth_is_refused_without_echoing_it() {
        let five: Vec<String> = (0..5).map(|index| format!("abc-{index}d23")).collect();
        assert_eq!(manual_trailer_plates(&five).unwrap().len(), 5);
        let mut six = five.clone();
        six.push("XYZ9Z99".to_string());
        let (field, message) = field_of(manual_trailer_plates(&six).unwrap_err());
        assert_eq!(field, "trailer_plates");
        assert_eq!(message, "Informe no máximo 5 placas da carreta.");
        assert!(!message.contains("XYZ"));
        let mut with_blank = five;
        with_blank.push(" - ".to_string());
        assert_eq!(manual_trailer_plates(&with_blank).unwrap().len(), 5);
    }

    #[test]
    fn more_than_20_entries_are_refused_before_any_is_parsed() {
        let blanks = vec![" - ".to_string(); 20];
        assert!(manual_trailer_plates(&blanks).unwrap().is_empty());
        let mut many = blanks;
        many.push("Q".repeat(201));
        assert_eq!(
            field_of(manual_trailer_plates(&many).unwrap_err()),
            (
                "trailer_plates",
                "Informe no máximo 5 placas da carreta.".to_string()
            )
        );
    }

    #[test]
    fn a_plate_error_never_contains_the_plate() {
        let long = "Q".repeat(201);
        let (_, message) = field_of(manual_trailer_plates(&[long]).unwrap_err());
        assert!(!message.contains("QQQ"));
    }

    #[test]
    fn the_number_is_shown_as_m_and_found_from_a_search() {
        assert_eq!(manual_code(12), "M-12");
        assert_eq!(manual_number("M-12"), Some(12));
        assert_eq!(manual_number("12"), Some(12));
        assert_eq!(manual_number("m-12"), Some(12));
        assert_eq!(manual_number("M-"), None);
        assert_eq!(manual_number("12a"), None);
        assert_eq!(manual_number("0"), None);
    }

    #[test]
    fn an_outbound_ticket_takes_no_discount() {
        assert_eq!(
            field_of(check_manual_discounts(Direction::Outbound, 1).unwrap_err()),
            ("discounts", "Ticket de saída não tem desconto.".to_string())
        );
        assert!(check_manual_discounts(Direction::Outbound, 0).is_ok());
        assert!(check_manual_discounts(Direction::Inbound, 3).is_ok());
    }

    #[test]
    fn a_discount_kind_name_is_trimmed_and_counted_in_characters() {
        let shortest = "a".repeat(MANUAL_DISCOUNT_KIND_NAME_MIN_CHARS);
        let longest = "é".repeat(MANUAL_DISCOUNT_KIND_NAME_MAX_CHARS);
        assert_eq!(
            manual_discount_kind_name(&format!("  {shortest}  ")).unwrap(),
            shortest
        );
        assert_eq!(manual_discount_kind_name(&longest).unwrap(), longest);
        assert_eq!(
            field_of(
                manual_discount_kind_name(&"a".repeat(MANUAL_DISCOUNT_KIND_NAME_MIN_CHARS - 1))
                    .unwrap_err()
            ),
            ("name", "Use pelo menos 3 caracteres.".to_string())
        );
        assert_eq!(
            field_of(
                manual_discount_kind_name(&"é".repeat(MANUAL_DISCOUNT_KIND_NAME_MAX_CHARS + 1))
                    .unwrap_err()
            ),
            ("name", "Use no máximo 60 caracteres.".to_string())
        );
    }

    #[test]
    fn a_discount_kind_name_needs_a_letter_or_a_digit() {
        for name in ["...", "- / -", "   ---   "] {
            assert_eq!(
                field_of(manual_discount_kind_name(name).unwrap_err()),
                ("name", MANUAL_DISCOUNT_KIND_NAME_NEEDS_ALNUM.to_string()),
                "{name}"
            );
        }
        assert_eq!(manual_discount_kind_name("Nº 2").unwrap(), "Nº 2");
        assert_eq!(manual_discount_kind_name("Ç-ã").unwrap(), "Ç-ã");
    }

    #[test]
    fn a_blank_name_or_one_with_a_control_character_is_refused() {
        assert_eq!(
            field_of(manual_discount_kind_name("   ").unwrap_err()),
            ("name", "Informe o nome do tipo de desconto.".to_string())
        );
        assert_eq!(
            field_of(manual_discount_kind_name("Umi\u{2029}dade").unwrap_err()),
            (
                "name",
                "O nome não pode ter quebra de linha nem caracteres de controle.".to_string()
            )
        );
        assert_eq!(
            field_of(manual_discount_kind_name("Umi\ndade").unwrap_err()),
            (
                "name",
                "O nome não pode ter quebra de linha nem caracteres de controle.".to_string()
            )
        );
    }
}
