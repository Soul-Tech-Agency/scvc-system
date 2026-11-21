use std::fmt;

use crate::error::DomainError;

const FIELD: &str = "document";
const MESSAGE: &str = "CPF ou CNPJ inválido.";
const CNPJ_FIRST_WEIGHTS: [u32; 12] = [5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
const CNPJ_SECOND_WEIGHTS: [u32; 13] = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentKind {
    Cpf,
    Cnpj,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Document {
    value: String,
    kind: DocumentKind,
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl Document {
    pub fn new(value: &str) -> Result<Self, DomainError> {
        let mut normalized = String::with_capacity(14);
        for character in value.chars() {
            if character.is_ascii_alphanumeric() {
                normalized.push(character.to_ascii_uppercase());
            } else if !matches!(character, '.' | '-' | '/' | ' ') {
                return Err(invalid());
            }
        }

        let kind = match normalized.len() {
            11 if is_valid_cpf(normalized.as_bytes()) => DocumentKind::Cpf,
            14 if is_valid_cnpj(normalized.as_bytes()) => DocumentKind::Cnpj,
            _ => return Err(invalid()),
        };

        Ok(Self {
            value: normalized,
            kind,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    pub fn kind(&self) -> DocumentKind {
        self.kind
    }

    pub fn root(&self) -> &str {
        match self.kind {
            DocumentKind::Cpf => &self.value,
            DocumentKind::Cnpj => &self.value[..8],
        }
    }
}

impl fmt::Display for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.value)
    }
}

fn invalid() -> DomainError {
    DomainError::invalid(FIELD, MESSAGE)
}

fn is_repeated(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| *byte == bytes[0])
}

fn check_digit(sum: u32) -> u32 {
    match sum % 11 {
        0 | 1 => 0,
        remainder => 11 - remainder,
    }
}

fn digit(byte: u8) -> u32 {
    u32::from(byte - b'0')
}

fn is_valid_cpf(bytes: &[u8]) -> bool {
    if !bytes.iter().all(u8::is_ascii_digit) || is_repeated(bytes) {
        return false;
    }

    let weighted = |length: usize| -> u32 {
        bytes[..length]
            .iter()
            .zip((2..=length as u32 + 1).rev())
            .map(|(byte, weight)| digit(*byte) * weight)
            .sum()
    };

    check_digit(weighted(9)) == digit(bytes[9]) && check_digit(weighted(10)) == digit(bytes[10])
}

fn is_valid_cnpj(bytes: &[u8]) -> bool {
    let (base, check) = bytes.split_at(12);
    if !base
        .iter()
        .all(|byte| byte.is_ascii_digit() || byte.is_ascii_uppercase())
        || !check.iter().all(u8::is_ascii_digit)
        || is_repeated(bytes)
    {
        return false;
    }

    let weighted = |weights: &[u32]| -> u32 {
        bytes
            .iter()
            .zip(weights)
            .map(|(byte, weight)| digit(*byte) * weight)
            .sum()
    };

    check_digit(weighted(&CNPJ_FIRST_WEIGHTS)) == digit(check[0])
        && check_digit(weighted(&CNPJ_SECOND_WEIGHTS)) == digit(check[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_value() {
        let output = format!("{:?}", Document::new("529.982.247-25").unwrap());

        assert!(!output.contains("52998224725"));
    }

    fn is_invalid(value: &str) -> bool {
        matches!(
            Document::new(value),
            Err(DomainError::Invalid {
                field: "document",
                ..
            })
        )
    }

    #[test]
    fn accepts_valid_alphanumeric_cnpj() {
        let document = Document::new("12ABC34501DE35").ok();

        assert_eq!(
            document.as_ref().map(Document::kind),
            Some(DocumentKind::Cnpj)
        );
    }

    #[test]
    fn accepts_valid_numeric_cnpj() {
        let document = Document::new("11222333000181").ok();

        assert_eq!(
            document.as_ref().map(Document::kind),
            Some(DocumentKind::Cnpj)
        );
    }

    #[test]
    fn accepts_valid_cpf() {
        let document = Document::new("52998224725").ok();

        assert_eq!(
            document.as_ref().map(Document::kind),
            Some(DocumentKind::Cpf)
        );
    }

    #[test]
    fn rejects_alphanumeric_cnpj_with_last_digit_changed() {
        assert!(is_invalid("12ABC34501DE36"));
    }

    #[test]
    fn rejects_numeric_cnpj_with_last_digit_changed() {
        assert!(is_invalid("11222333000182"));
    }

    #[test]
    fn rejects_cpf_with_last_digit_changed() {
        assert!(is_invalid("52998224726"));
    }

    #[test]
    fn rejects_cpf_with_first_check_digit_changed() {
        assert!(is_invalid("52998224715"));
    }

    #[test]
    fn rejects_cnpj_with_first_check_digit_changed() {
        assert!(is_invalid("11222333000171"));
    }

    #[test]
    fn rejects_repeated_sequences() {
        assert!(is_invalid("00000000000000"));
        assert!(is_invalid("11111111111"));
        assert!(is_invalid("00000000000"));
    }

    #[test]
    fn rejects_wrong_lengths() {
        assert!(is_invalid(""));
        assert!(is_invalid("5299822472"));
        assert!(is_invalid("529982247250"));
        assert!(is_invalid("112223330001811"));
    }

    #[test]
    fn rejects_letters_in_cpf() {
        assert!(is_invalid("5299822472A"));
    }

    #[test]
    fn rejects_letters_in_cnpj_check_digits() {
        assert!(is_invalid("12ABC34501DE3A"));
    }

    #[test]
    fn rejects_unexpected_characters() {
        assert!(is_invalid("529*982*247-25"));
        assert!(is_invalid("5299822472５"));
    }

    #[test]
    fn removes_mask_from_cpf() {
        let document = Document::new("529.982.247-25").ok();

        assert_eq!(document.as_ref().map(Document::as_str), Some("52998224725"));
    }

    #[test]
    fn removes_mask_from_cnpj() {
        let document = Document::new("11.222.333/0001-81").ok();

        assert_eq!(
            document.as_ref().map(Document::as_str),
            Some("11222333000181")
        );
    }

    #[test]
    fn uppercases_alphanumeric_cnpj() {
        let document = Document::new("12.abc.345/01de-35").ok();

        assert_eq!(
            document.as_ref().map(Document::as_str),
            Some("12ABC34501DE35")
        );
    }

    #[test]
    fn root_of_cpf_is_the_whole_document() {
        let document = Document::new("52998224725").ok();

        assert_eq!(document.as_ref().map(Document::root), Some("52998224725"));
    }

    #[test]
    fn root_of_cnpj_is_its_first_eight_characters() {
        let document = Document::new("12ABC34501DE35").ok();

        assert_eq!(document.as_ref().map(Document::root), Some("12ABC345"));
    }

    #[test]
    fn documents_are_compared_by_value() {
        assert_eq!(
            Document::new("529.982.247-25").ok(),
            Document::new("52998224725").ok()
        );
    }

    #[test]
    fn matriz_and_filial_share_the_root() {
        let matriz = Document::new("11.222.333/0001-81").ok();
        let filial = Document::new("11.222.333/0002-62").ok();

        assert_eq!(
            matriz.as_ref().map(Document::root),
            filial.as_ref().map(Document::root)
        );
    }

    #[test]
    fn alphanumeric_matriz_and_filial_share_the_root() {
        let matriz = Document::new("12ABC34501DE35").ok();
        let filial = Document::new("12ABC345000269").ok();

        assert_eq!(matriz.as_ref().map(Document::root), Some("12ABC345"));
        assert_eq!(filial.as_ref().map(Document::root), Some("12ABC345"));
    }

    #[test]
    fn rejects_repeated_letters() {
        assert!(is_invalid("AAAAAAAAAAAAAA"));
    }

    #[test]
    fn display_gives_the_normalized_value() {
        let document = Document::new("529.982.247-25").ok();

        assert_eq!(document.map(|d| d.to_string()), Some("52998224725".into()));
    }
}
