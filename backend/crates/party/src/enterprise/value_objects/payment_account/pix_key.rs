use std::str::FromStr;

use shared_kernel::DomainError;
use shared_kernel::value_objects::{Document, Email, Phone};
use uuid::Uuid;

use super::invalid;

const RANDOM_KEY_LENGTH: usize = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PixKeyType {
    Document,
    Phone,
    Email,
    Random,
}

impl PixKeyType {
    pub fn as_str(&self) -> &'static str {
        match self {
            PixKeyType::Document => "document",
            PixKeyType::Phone => "phone",
            PixKeyType::Email => "email",
            PixKeyType::Random => "random",
        }
    }
}

impl FromStr for PixKeyType {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "document" => Ok(PixKeyType::Document),
            "phone" => Ok(PixKeyType::Phone),
            "email" => Ok(PixKeyType::Email),
            "random" => Ok(PixKeyType::Random),
            _ => Err(invalid("pix_key_type", "Tipo de chave PIX inválido.")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixKey {
    key_type: PixKeyType,
    value: String,
}

impl PixKey {
    pub fn new(key_type: PixKeyType, input: &str) -> Result<Self, DomainError> {
        if input.trim().is_empty() {
            return Err(invalid("pix_key", "Informe a chave PIX."));
        }

        let value = match key_type {
            PixKeyType::Document => Document::new(input)
                .ok()
                .map(|document| document.as_str().to_string()),
            PixKeyType::Phone => Phone::new(input)
                .ok()
                .map(|phone| phone.as_str().to_string()),
            PixKeyType::Email => Email::new(input)
                .ok()
                .map(|email| email.as_str().to_string()),
            PixKeyType::Random => random(input),
        }
        .ok_or_else(|| invalid("pix_key", "A chave PIX não é válida para o tipo escolhido."))?;

        Ok(Self { key_type, value })
    }

    pub fn key_type(&self) -> PixKeyType {
        self.key_type
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }
}

fn random(input: &str) -> Option<String> {
    let value = input.trim();
    if value.len() != RANDOM_KEY_LENGTH {
        return None;
    }
    Uuid::try_parse(value)
        .ok()
        .map(|uuid| uuid.hyphenated().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mismatch(key_type: PixKeyType, input: &str) {
        match PixKey::new(key_type, input) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "pix_key");
                assert_eq!(message, "A chave PIX não é válida para o tipo escolhido.");
            }
            other => panic!("expected a mismatched key for {input}, got {other:?}"),
        }
    }

    #[test]
    fn a_document_key_is_kept_without_punctuation() {
        let key = PixKey::new(PixKeyType::Document, "529.982.247-25").unwrap();

        assert_eq!(key.as_str(), "52998224725");
        assert_eq!(key.key_type(), PixKeyType::Document);
        assert_eq!(
            PixKey::new(PixKeyType::Document, "11.222.333/0001-81")
                .unwrap()
                .as_str(),
            "11222333000181"
        );
    }

    #[test]
    fn a_phone_key_is_kept_in_e164() {
        assert_eq!(
            PixKey::new(PixKeyType::Phone, "(14) 99999-1111")
                .unwrap()
                .as_str(),
            "+5514999991111"
        );
    }

    #[test]
    fn an_email_key_is_kept_in_lowercase() {
        assert_eq!(
            PixKey::new(PixKeyType::Email, " Joao@Example.COM ")
                .unwrap()
                .as_str(),
            "joao@example.com"
        );
    }

    #[test]
    fn a_random_key_is_kept_in_lowercase_with_its_hyphens() {
        assert_eq!(
            PixKey::new(PixKeyType::Random, "7D9F0C3A-1B2C-4D5E-8F90-A1B2C3D4E5F6")
                .unwrap()
                .as_str(),
            "7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5f6"
        );
    }

    #[test]
    fn a_key_that_does_not_match_its_type_is_refused_on_pix_key() {
        mismatch(PixKeyType::Document, "529.982.247-24");
        mismatch(PixKeyType::Document, "11.222.333/0001-80");
        mismatch(PixKeyType::Phone, "123");
        mismatch(PixKeyType::Phone, "joao@example.com");
        mismatch(PixKeyType::Email, "joao@");
        mismatch(PixKeyType::Email, "(14) 99999-1111");
        mismatch(PixKeyType::Random, "not-a-uuid");
        mismatch(PixKeyType::Random, "7d9f0c3a1b2c4d5e8f90a1b2c3d4e5f6");
        mismatch(PixKeyType::Random, "52998224725");
    }

    #[test]
    fn a_random_key_ignores_surrounding_spaces_and_refuses_other_uuid_forms() {
        assert_eq!(
            PixKey::new(
                PixKeyType::Random,
                "  7D9F0C3A-1B2C-4D5E-8F90-A1B2C3D4E5F6 "
            )
            .unwrap()
            .as_str(),
            "7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5f6"
        );
        mismatch(PixKeyType::Random, "7d9f0c3a1b2c-4d5e-8f90-a1b2c3d4e5f6-");
        mismatch(PixKeyType::Random, "{7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5f6}");
        mismatch(
            PixKeyType::Random,
            "urn:uuid:7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5f6",
        );
        mismatch(PixKeyType::Random, "7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5fg");
    }

    #[test]
    fn a_document_key_accepts_an_alphanumeric_cnpj_and_refuses_a_wrong_check_digit() {
        assert_eq!(
            PixKey::new(PixKeyType::Document, "12.ABC.345/01DE-35")
                .unwrap()
                .as_str(),
            "12ABC34501DE35"
        );
        mismatch(PixKeyType::Document, "12ABC34501DE36");
    }

    #[test]
    fn a_blank_key_asks_for_the_key() {
        assert!(matches!(
            PixKey::new(PixKeyType::Email, "  "),
            Err(DomainError::Invalid { field: "pix_key", message }) if message == "Informe a chave PIX."
        ));
    }

    #[test]
    fn the_key_type_round_trips_through_its_text() {
        for key_type in [
            PixKeyType::Document,
            PixKeyType::Phone,
            PixKeyType::Email,
            PixKeyType::Random,
        ] {
            assert_eq!(key_type.as_str().parse::<PixKeyType>().unwrap(), key_type);
        }
        assert_eq!(
            [
                PixKeyType::Document,
                PixKeyType::Phone,
                PixKeyType::Email,
                PixKeyType::Random
            ]
            .map(|key_type| key_type.as_str()),
            ["document", "phone", "email", "random"]
        );
        assert!("cpf".parse::<PixKeyType>().is_err());
    }
}
