use crate::error::DomainError;
use crate::value_objects::{Document, DocumentKind};

const LENGTH: usize = 44;
const ISSUER: std::ops::Range<usize> = 6..20;
const ISSUER_LETTERS: std::ops::Range<usize> = 6..18;
const CPF_PADDING: &str = "000";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccessKey(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyParts {
    pub state_code: u8,
    pub year: u16,
    pub month: u8,
    pub issuer: String,
    pub model: u8,
    pub series: u16,
    pub number: u32,
    pub emission_type: u8,
    pub numeric_code: String,
    pub check_digit: u8,
}

/// Who the key's issuer positions name. A key stores a CPF as `000` plus its 11 digits, and a
/// CNPJ whose root starts with `000` looks the same, so a digit-only key may hold either: the
/// key alone cannot tell, and the caller compares with the note's `emit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyIssuer {
    Cnpj(Document),
    Cpf(Document),
    Either { cnpj: Document, cpf: Document },
    Unknown,
}

impl KeyIssuer {
    pub fn names(&self, document: &Document) -> bool {
        match self {
            Self::Cnpj(found) | Self::Cpf(found) => found == document,
            Self::Either { cnpj, cpf } => cnpj == document || cpf == document,
            Self::Unknown => false,
        }
    }
}

impl KeyParts {
    pub fn issuer_document(&self) -> KeyIssuer {
        let cnpj = Document::new(&self.issuer)
            .ok()
            .filter(|document| document.kind() == DocumentKind::Cnpj);
        let cpf = self
            .issuer
            .strip_prefix(CPF_PADDING)
            .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|digits| Document::new(digits).ok())
            .filter(|document| document.kind() == DocumentKind::Cpf);
        match (cnpj, cpf) {
            (Some(cnpj), Some(cpf)) => KeyIssuer::Either { cnpj, cpf },
            (Some(cnpj), None) => KeyIssuer::Cnpj(cnpj),
            (None, Some(cpf)) => KeyIssuer::Cpf(cpf),
            (None, None) => KeyIssuer::Unknown,
        }
    }
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "access_key",
        message: message.to_string(),
    }
}

pub fn check_digit(characters: &[u8]) -> u8 {
    let sum: u32 = characters
        .iter()
        .rev()
        .enumerate()
        .map(|(index, character)| {
            u32::from(character.saturating_sub(b'0')) * (2 + (index as u32 % 8))
        })
        .sum();
    match sum % 11 {
        0 | 1 => 0,
        remainder => (11 - remainder) as u8,
    }
}

fn has_valid_layout(bytes: &[u8]) -> bool {
    bytes.len() == LENGTH
        && bytes.iter().enumerate().all(|(index, byte)| {
            byte.is_ascii_digit() || (ISSUER_LETTERS.contains(&index) && byte.is_ascii_uppercase())
        })
}

impl AccessKey {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !character.is_whitespace() && *character != '.')
            .map(|character| character.to_ascii_uppercase())
            .collect();
        Self::checked(value)
    }

    /// The key exactly as written, with no paste cleaning: what an `Id` or a `chNFe` holds.
    pub fn parse_strict(input: &str) -> Result<Self, DomainError> {
        Self::checked(input.to_string())
    }

    fn checked(value: String) -> Result<Self, DomainError> {
        if value.is_empty() {
            return Err(invalid("Informe a chave de acesso."));
        }
        let bytes = value.as_bytes();
        if !has_valid_layout(bytes) {
            return Err(invalid("A chave de acesso tem 44 números."));
        }
        if check_digit(&bytes[..LENGTH - 1]) != bytes[LENGTH - 1] - b'0' {
            return Err(invalid("Chave de acesso inválida. Confira os números."));
        }
        let issuer = &value[ISSUER];
        let alphanumeric = issuer.bytes().any(|byte| byte.is_ascii_uppercase());
        if alphanumeric
            && !Document::new(issuer).is_ok_and(|document| document.kind() == DocumentKind::Cnpj)
        {
            return Err(invalid("Chave de acesso inválida. Confira os números."));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn model(&self) -> u8 {
        self.number_at(20..22) as u8
    }

    pub fn parts(&self) -> KeyParts {
        KeyParts {
            state_code: self.number_at(0..2) as u8,
            year: 2000 + self.number_at(2..4) as u16,
            month: self.number_at(4..6) as u8,
            issuer: self.0[ISSUER].to_string(),
            model: self.model(),
            series: self.number_at(22..25) as u16,
            number: self.number_at(25..34),
            emission_type: self.number_at(34..35) as u8,
            numeric_code: self.0[35..43].to_string(),
            check_digit: self.number_at(43..44) as u8,
        }
    }

    fn number_at(&self, range: std::ops::Range<usize>) -> u32 {
        self.0.as_bytes()[range]
            .iter()
            .fold(0, |total, digit| total * 10 + u32::from(digit - b'0'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "35260512345678000199550010000000011123456784";
    const ALPHANUMERIC: &str = "41260712ABC34501DE35550010000012341123456788";

    fn message_of(input: &str) -> String {
        match AccessKey::new(input) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "access_key");
                message
            }
            other => panic!("expected an invalid key, got {other:?}"),
        }
    }

    fn with_check_digit(body: &str) -> String {
        format!("{body}{}", check_digit(body.as_bytes()))
    }

    fn alphanumeric_key() -> String {
        ALPHANUMERIC.to_string()
    }

    #[test]
    fn accepts_forty_four_digits_whose_last_one_checks_the_others() {
        let key = AccessKey::new(VALID).unwrap();

        assert_eq!(key.as_str(), VALID);
    }

    #[test]
    fn computes_the_check_digit_with_weights_two_to_nine_from_the_right() {
        assert_eq!(check_digit(&VALID.as_bytes()[..43]), 4);
        assert_eq!(check_digit(b"1"), 9);
        assert_eq!(check_digit(b"11"), 6);
        assert_eq!(check_digit(b"00000000"), 0);
        assert_eq!(check_digit(b"5"), 1);
    }

    #[test]
    fn a_remainder_of_zero_or_one_gives_zero() {
        assert_eq!(check_digit(b"3"), 5);
        assert_eq!(check_digit(b"6"), 0);
        assert_eq!(check_digit(b"0"), 0);
    }

    #[test]
    fn a_letter_is_valued_at_its_ascii_code_minus_forty_eight() {
        assert_eq!(check_digit(b"A"), 0);
        assert_eq!(check_digit(b"Z"), 4);
        assert_eq!(check_digit(b"0A"), check_digit(b"A"));
    }

    #[test]
    fn the_check_digit_of_a_key_with_an_alphanumeric_cnpj_follows_annex_ii() {
        let body = "41260712ABC34501DE3555001000001234112345678";
        let sum: u32 = body
            .bytes()
            .rev()
            .enumerate()
            .map(|(index, byte)| (u32::from(byte) - 48) * (2 + index as u32 % 8))
            .sum();
        let expected = match 11 - sum % 11 {
            dv if dv >= 10 => 0,
            dv => dv as u8,
        };

        assert_eq!(expected, 8);
        assert_eq!(check_digit(body.as_bytes()), expected);
        assert_eq!(alphanumeric_key(), format!("{body}{expected}"));
    }

    #[test]
    fn accepts_a_key_holding_an_alphanumeric_cnpj_and_reads_its_parts() {
        let text = alphanumeric_key();
        let key = AccessKey::new(&text).unwrap();
        let parts = key.parts();

        assert_eq!(key.as_str(), text);
        assert_eq!(parts.state_code, 41);
        assert_eq!(parts.year, 2026);
        assert_eq!(parts.month, 7);
        assert_eq!(parts.issuer, "12ABC34501DE35");
        assert_eq!(
            parts.issuer_document(),
            KeyIssuer::Cnpj(Document::new("12ABC34501DE35").unwrap())
        );
        assert_eq!(parts.model, 55);
        assert_eq!(key.model(), 55);
        assert_eq!(parts.series, 1);
        assert_eq!(parts.number, 1234);
        assert_eq!(parts.emission_type, 1);
        assert_eq!(parts.numeric_code, "12345678");
    }

    #[test]
    fn a_lowercase_alphanumeric_key_is_normalized_to_uppercase() {
        let text = alphanumeric_key();

        assert_eq!(AccessKey::new(&text.to_lowercase()).unwrap().as_str(), text);
    }

    #[test]
    fn a_tampered_letter_fails_the_check_digit() {
        let tampered = alphanumeric_key().replacen("ABC", "ABD", 1);

        assert_eq!(
            message_of(&tampered),
            "Chave de acesso inválida. Confira os números."
        );
    }

    #[test]
    fn letters_whose_cnpj_does_not_check_are_refused_even_with_a_right_key_digit() {
        let key = with_check_digit("412607ABCDEFGHIJKL0055001000001234112345678");

        assert_eq!(
            message_of(&key),
            "Chave de acesso inválida. Confira os números."
        );
    }

    #[test]
    fn letters_outside_the_cnpj_positions_are_refused() {
        for key in [
            format!("A{}", &VALID[1..]),
            format!("{}A{}", &VALID[..20], &VALID[21..]),
            format!("{}A", &ALPHANUMERIC[..43]),
        ] {
            assert_eq!(
                message_of(&key),
                "A chave de acesso tem 44 números.",
                "{key}"
            );
        }
    }

    #[test]
    fn reads_the_parts_of_a_numeric_key() {
        let parts = AccessKey::new(VALID).unwrap().parts();

        assert_eq!(parts.state_code, 35);
        assert_eq!(parts.year, 2026);
        assert_eq!(parts.month, 5);
        assert_eq!(parts.issuer, "12345678000199");
        assert_eq!(parts.model, 55);
        assert_eq!(parts.series, 1);
        assert_eq!(parts.number, 1);
        assert_eq!(parts.emission_type, 1);
        assert_eq!(parts.numeric_code, "12345678");
        assert_eq!(parts.check_digit, 4);
    }

    #[test]
    fn the_issuer_of_a_rural_producer_key_is_the_cpf_after_three_zeros() {
        let key = with_check_digit("4126070005299822472555001000000001112345678");
        let issuer = AccessKey::new(&key).unwrap().parts().issuer_document();

        assert_eq!(
            issuer,
            KeyIssuer::Cpf(Document::new("52998224725").unwrap())
        );
        assert!(issuer.names(&Document::new("52998224725").unwrap()));
        assert!(!issuer.names(&Document::new("11222333000181").unwrap()));
    }

    #[test]
    fn a_digit_only_key_whose_issuer_reads_as_both_a_cpf_and_a_cnpj_is_never_guessed() {
        let key = with_check_digit("4126070000012345679755001000000001112345678");
        let issuer = AccessKey::new(&key).unwrap().parts().issuer_document();
        let cpf = Document::new("00123456797").unwrap();
        let cnpj = Document::new("00000123456797").unwrap();

        assert_eq!(
            issuer,
            KeyIssuer::Either {
                cnpj: cnpj.clone(),
                cpf: cpf.clone()
            }
        );
        assert!(issuer.names(&cpf) && issuer.names(&cnpj));
    }

    #[test]
    fn a_cnpj_key_is_never_read_as_a_cpf_and_a_bad_issuer_is_unknown() {
        let key = with_check_digit("4126071122233300018155001000000001112345678");
        let cnpj = AccessKey::new(&key).unwrap().parts().issuer_document();
        let unknown = with_check_digit("4126071111111111111155001000000001112345678");

        assert_eq!(
            cnpj,
            KeyIssuer::Cnpj(Document::new("11222333000181").unwrap())
        );
        assert_eq!(
            AccessKey::new(&unknown).unwrap().parts().issuer_document(),
            KeyIssuer::Unknown
        );
        assert!(!KeyIssuer::Unknown.names(&Document::new("11222333000181").unwrap()));
    }

    #[test]
    fn letters_in_the_cnpj_check_digit_positions_are_refused() {
        for position in [18, 19] {
            let mut key = ALPHANUMERIC.as_bytes().to_vec();
            key[position] = b'A';
            let key = String::from_utf8(key).unwrap();
            let fixed = with_check_digit(&key[..43]);

            assert_eq!(
                message_of(&key),
                "A chave de acesso tem 44 números.",
                "{key}"
            );
            assert_eq!(
                message_of(&fixed),
                "A chave de acesso tem 44 números.",
                "{fixed}"
            );
        }
    }

    #[test]
    fn the_strict_parse_takes_the_key_only_as_written() {
        let spaced = format!("{} {}", &VALID[..22], &VALID[22..]);
        let dotted = format!("{}.{}", &VALID[..22], &VALID[22..]);

        assert_eq!(AccessKey::parse_strict(VALID).unwrap().as_str(), VALID);
        assert_eq!(
            AccessKey::parse_strict(ALPHANUMERIC).unwrap().as_str(),
            ALPHANUMERIC
        );
        for input in [
            spaced,
            dotted,
            ALPHANUMERIC.to_lowercase(),
            format!(" {VALID}"),
            format!("{VALID}\n"),
        ] {
            assert!(AccessKey::parse_strict(&input).is_err(), "{input:?}");
            assert!(AccessKey::new(&input).is_ok(), "{input:?}");
        }
        assert!(AccessKey::parse_strict("").is_err());
    }

    #[test]
    fn cleans_the_spaces_and_dots_of_a_paste() {
        let spaced = VALID
            .as_bytes()
            .chunks(4)
            .map(|chunk| std::str::from_utf8(chunk).unwrap())
            .collect::<Vec<_>>()
            .join(" ");

        assert_eq!(AccessKey::new(&spaced).unwrap().as_str(), VALID);
    }

    #[test]
    fn rejects_a_wrong_check_digit() {
        let wrong = format!("{}1", &VALID[..43]);

        assert_eq!(
            message_of(&wrong),
            "Chave de acesso inválida. Confira os números."
        );
    }

    #[test]
    fn rejects_a_key_without_forty_four_digits() {
        assert_eq!(
            message_of(&VALID[..43]),
            "A chave de acesso tem 44 números."
        );
        assert_eq!(
            message_of(&format!("{}A", &VALID[..43])),
            "A chave de acesso tem 44 números."
        );
        assert_eq!(message_of("  "), "Informe a chave de acesso.");
        assert_eq!(
            message_of("3526051234567800019955001000000001112345678é"),
            "A chave de acesso tem 44 números."
        );
    }
}
