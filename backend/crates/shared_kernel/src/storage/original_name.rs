use std::fmt;

use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

use crate::text::normalize_for_search;

pub const ORIGINAL_NAME_MAX_CHARS: usize = 255;

#[derive(Clone, PartialEq, Eq)]
pub struct OriginalName(String);

impl fmt::Debug for OriginalName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("OriginalName(..)")
    }
}

fn is_hidden(character: char) -> bool {
    character.is_control()
        || matches!(
            character.general_category(),
            GeneralCategory::Format
                | GeneralCategory::LineSeparator
                | GeneralCategory::ParagraphSeparator
        )
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decoded(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = hex(*bytes.get(index + 1)?)?;
            let low = hex(*bytes.get(index + 2)?)?;
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

fn extended(value: &str) -> Option<String> {
    let mut parts = value.splitn(3, '\'');
    let charset = parts.next()?;
    let _language = parts.next()?;
    let encoded = parts.next()?;
    charset
        .eq_ignore_ascii_case("utf-8")
        .then(|| percent_decoded(encoded))
        .flatten()
}

fn unquoted(value: &str) -> String {
    let Some(inner) = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
    else {
        return value.to_string();
    };
    let mut text = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => text.extend(characters.next()),
            other => text.push(other),
        }
    }
    text
}

fn parameters(header: &str) -> Vec<(String, &str)> {
    let mut pieces = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut start = 0;
    for (index, character) in header.char_indices() {
        match character {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => {
                pieces.push(&header[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    pieces.push(&header[start..]);
    pieces
        .into_iter()
        .skip(1)
        .filter_map(|piece| piece.trim().split_once('='))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim()))
        .collect()
}

impl OriginalName {
    pub fn new(input: &str) -> Option<Self> {
        let segment = input.rsplit(['/', '\\']).next().unwrap_or(input);
        let cleaned: String = segment
            .nfc()
            .filter(|character| !is_hidden(*character))
            .collect();
        let trimmed = cleaned.trim();
        let cut: String = trimmed.chars().take(ORIGINAL_NAME_MAX_CHARS).collect();
        let name = cut.trim_end();
        if name.is_empty() {
            return None;
        }
        Some(Self(name.to_string()))
    }

    pub fn from_content_disposition(header: &str) -> Option<Self> {
        let parameters = parameters(header);
        let extended_name = parameters
            .iter()
            .find(|(name, _)| name == "filename*")
            .and_then(|(_, value)| extended(value));
        let plain_name = || {
            parameters
                .iter()
                .find(|(name, _)| name == "filename")
                .map(|(_, value)| unquoted(value))
        };
        extended_name
            .or_else(plain_name)
            .and_then(|name| Self::new(&name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn search_text(&self) -> String {
        let spaced: String = self
            .0
            .chars()
            .map(|character| match character {
                '.' | '_' | '-' => ' ',
                other => other,
            })
            .collect();
        normalize_for_search(&spaced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(input: &str) -> Option<String> {
        OriginalName::new(input).map(|name| name.as_str().to_string())
    }

    #[test]
    fn keeps_only_the_last_path_segment() {
        assert_eq!(
            name("C:\\Users\\ana\\nota 123.pdf").as_deref(),
            Some("nota 123.pdf")
        );
        assert_eq!(name("../../etc/passwd").as_deref(), Some("passwd"));
        assert_eq!(name("/tmp/").as_deref(), None);
    }

    #[test]
    fn normalizes_to_nfc_and_trims() {
        assert_eq!(
            name("  Joa\u{0303}o comprovante.jpg \t").as_deref(),
            Some("João comprovante.jpg")
        );
    }

    #[test]
    fn removes_control_and_bidi_characters() {
        assert_eq!(
            name("recibo\u{202E}fdp.exe\u{0000}\n\u{2066}.pdf").as_deref(),
            Some("recibofdp.exe.pdf")
        );
        assert_eq!(name("\u{200E}\u{200F}\u{061C}").as_deref(), None);
    }

    #[test]
    fn removes_invisible_format_characters_and_line_and_paragraph_separators() {
        assert_eq!(
            name("re\u{200B}ci\u{200C}bo\u{200D}\u{2060}\u{FEFF}\u{00AD}.pdf").as_deref(),
            Some("recibo.pdf")
        );
        assert_eq!(
            name("nota\u{2028}fiscal\u{2029}.xml").as_deref(),
            Some("notafiscal.xml")
        );
        assert_eq!(
            name("boleto\u{E0041}\u{E007F}\u{180E}.pdf").as_deref(),
            Some("boleto.pdf")
        );
        assert_eq!(name("\u{FEFF}\u{200B}"), None);
    }

    #[test]
    fn dots_alone_are_kept_as_a_display_name() {
        assert_eq!(name(".").as_deref(), Some("."));
        assert_eq!(name("..").as_deref(), Some(".."));
    }

    #[test]
    fn cuts_to_two_hundred_fifty_five_characters() {
        let long = "ç".repeat(300);

        let cut = name(&long).unwrap();

        assert_eq!(cut.chars().count(), 255);
        assert_eq!(
            name(&format!("{} x", "a".repeat(254))).as_deref(),
            Some(&*"a".repeat(254))
        );
    }

    #[test]
    fn an_empty_result_is_no_name() {
        for input in ["", "   ", "\u{0007}", "a/"] {
            assert_eq!(name(input), None, "{input:?}");
        }
    }

    #[test]
    fn debug_never_shows_the_name() {
        let original = OriginalName::new("CPF 529.982.247-25.pdf").unwrap();

        assert_eq!(format!("{original:?}"), "OriginalName(..)");
        assert_eq!(format!("{:?}", Some(original)), "Some(OriginalName(..))");
    }

    #[test]
    fn reads_the_plain_file_name_of_a_part() {
        let header = "form-data; name=\"file\"; filename=\"nota \\\"fiscal\\\"; 1.pdf\"";

        assert_eq!(
            OriginalName::from_content_disposition(header)
                .unwrap()
                .as_str(),
            "nota \"fiscal\"; 1.pdf"
        );
        assert_eq!(
            OriginalName::from_content_disposition("form-data; name=file; filename=boleto.pdf")
                .unwrap()
                .as_str(),
            "boleto.pdf"
        );
    }

    #[test]
    fn prefers_the_extended_utf8_file_name() {
        let header =
            "form-data; name=\"file\"; filename=\"a.pdf\"; filename*=UTF-8''recibo%20Jo%C3%A3o.pdf";

        assert_eq!(
            OriginalName::from_content_disposition(header)
                .unwrap()
                .as_str(),
            "recibo João.pdf"
        );
    }

    #[test]
    fn a_bad_extended_name_falls_back_to_the_plain_one() {
        for header in [
            "form-data; filename=\"a.pdf\"; filename*=ISO-8859-1''recibo%E3.pdf",
            "form-data; filename=\"a.pdf\"; filename*=UTF-8''recibo%ZZ.pdf",
            "form-data; filename=\"a.pdf\"; filename*=UTF-8''recibo%C3.pdf",
            "form-data; filename=\"a.pdf\"; filename*=recibo.pdf",
        ] {
            assert_eq!(
                OriginalName::from_content_disposition(header)
                    .unwrap()
                    .as_str(),
                "a.pdf",
                "{header}"
            );
        }
    }

    #[test]
    fn a_part_without_a_file_name_has_no_name() {
        assert_eq!(
            OriginalName::from_content_disposition("form-data; name=\"file\""),
            None
        );
        assert_eq!(
            OriginalName::from_content_disposition("form-data; filename=\"\""),
            None
        );
        assert_eq!(OriginalName::from_content_disposition(""), None);
    }

    #[test]
    fn the_search_text_turns_separators_into_spaces_and_normalizes() {
        assert_eq!(
            OriginalName::new("Nota_Fiscal-123.PDF")
                .unwrap()
                .search_text(),
            "nota fiscal 123 pdf"
        );
        assert_eq!(
            OriginalName::new("Recibo João (março).jpg")
                .unwrap()
                .search_text(),
            "recibo joao marco jpg"
        );
    }
}
