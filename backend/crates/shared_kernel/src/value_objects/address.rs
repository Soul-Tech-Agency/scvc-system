use std::fmt;

use crate::error::DomainError;

const STATES: [&str; 27] = [
    "AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB", "PR",
    "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO",
];

pub struct AddressFields {
    pub street: String,
    pub number: String,
    pub complement: Option<String>,
    pub district: String,
    pub city: String,
    pub city_code: String,
    pub state: String,
    pub zip: String,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Address {
    street: String,
    number: String,
    complement: Option<String>,
    district: String,
    city: String,
    city_code: String,
    state: String,
    zip: String,
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Address").finish_non_exhaustive()
    }
}

impl Address {
    pub fn new(fields: AddressFields) -> Result<Self, DomainError> {
        let street = required(&fields.street, "address.street", "Informe a rua.")?;
        let number = required(&fields.number, "address.number", "Informe o número.")?;
        let district = required(&fields.district, "address.district", "Informe o bairro.")?;
        let city = required(&fields.city, "address.city", "Informe a cidade.")?;

        let complement = fields
            .complement
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);

        let city_code = fields.city_code.trim().to_string();
        if !is_digits(&city_code, 7) {
            return Err(DomainError::invalid(
                "address.city_code",
                "O código IBGE da cidade deve ter 7 dígitos.",
            ));
        }

        let state = fields.state.trim().to_ascii_uppercase();
        if !STATES.contains(&state.as_str()) {
            return Err(DomainError::invalid("address.state", "UF inválida."));
        }

        let zip: String = fields
            .zip
            .chars()
            .filter(|c| !matches!(c, '-' | '.' | ' '))
            .collect();
        if !is_digits(&zip, 8) {
            return Err(DomainError::invalid(
                "address.zip",
                "O CEP deve ter 8 dígitos.",
            ));
        }

        Ok(Self {
            street,
            number,
            complement,
            district,
            city,
            city_code,
            state,
            zip,
        })
    }

    pub fn street(&self) -> &str {
        &self.street
    }

    pub fn number(&self) -> &str {
        &self.number
    }

    pub fn complement(&self) -> Option<&str> {
        self.complement.as_deref()
    }

    pub fn district(&self) -> &str {
        &self.district
    }

    pub fn city(&self) -> &str {
        &self.city
    }

    pub fn city_code(&self) -> &str {
        &self.city_code
    }

    pub fn state(&self) -> &str {
        &self.state
    }

    pub fn zip(&self) -> &str {
        &self.zip
    }
}

fn required(value: &str, field: &'static str, message: &str) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(DomainError::invalid(field, message));
    }
    Ok(trimmed.to_string())
}

fn is_digits(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_every_field() {
        let output = format!("{:?}", Address::new(fields()).unwrap());

        for value in [
            "Rua das Flores",
            "100",
            "Sala 2",
            "Centro",
            "Marília",
            "3529005",
            "17500000",
        ] {
            assert!(!output.contains(value));
        }
    }

    fn fields() -> AddressFields {
        AddressFields {
            street: " Rua das Flores ".into(),
            number: "100".into(),
            complement: Some("Sala 2".into()),
            district: "Centro".into(),
            city: "Marília".into(),
            city_code: "3529005".into(),
            state: "SP".into(),
            zip: "17500-000".into(),
        }
    }

    fn invalid_field(fields: AddressFields) -> Option<&'static str> {
        match Address::new(fields) {
            Err(DomainError::Invalid { field, .. }) => Some(field),
            _ => None,
        }
    }

    #[test]
    fn accepts_a_complete_address() {
        let address = Address::new(fields()).ok();

        assert_eq!(
            address.as_ref().map(Address::street),
            Some("Rua das Flores")
        );
        assert_eq!(
            address.as_ref().and_then(Address::complement),
            Some("Sala 2")
        );
        assert_eq!(address.as_ref().map(Address::zip), Some("17500000"));
        assert_eq!(address.as_ref().map(Address::state), Some("SP"));
    }

    #[test]
    fn empty_complement_becomes_none() {
        let address = Address::new(AddressFields {
            complement: Some("  ".into()),
            ..fields()
        })
        .ok();

        assert_eq!(address.map(|a| a.complement().is_none()), Some(true));
    }

    #[test]
    fn rejects_empty_required_fields() {
        assert_eq!(
            invalid_field(AddressFields {
                street: " ".into(),
                ..fields()
            }),
            Some("address.street")
        );
        assert_eq!(
            invalid_field(AddressFields {
                number: "".into(),
                ..fields()
            }),
            Some("address.number")
        );
        assert_eq!(
            invalid_field(AddressFields {
                district: "".into(),
                ..fields()
            }),
            Some("address.district")
        );
        assert_eq!(
            invalid_field(AddressFields {
                city: "".into(),
                ..fields()
            }),
            Some("address.city")
        );
    }

    #[test]
    fn rejects_city_code_without_seven_digits() {
        assert_eq!(
            invalid_field(AddressFields {
                city_code: "352900".into(),
                ..fields()
            }),
            Some("address.city_code")
        );
        assert_eq!(
            invalid_field(AddressFields {
                city_code: "35290A5".into(),
                ..fields()
            }),
            Some("address.city_code")
        );
    }

    #[test]
    fn rejects_unknown_state() {
        assert_eq!(
            invalid_field(AddressFields {
                state: "XX".into(),
                ..fields()
            }),
            Some("address.state")
        );
    }

    #[test]
    fn uppercases_and_trims_the_state() {
        let address = Address::new(AddressFields {
            state: " sp ".into(),
            ..fields()
        })
        .ok();

        assert_eq!(address.as_ref().map(Address::state), Some("SP"));
    }

    #[test]
    fn rejects_zip_without_eight_digits() {
        assert_eq!(
            invalid_field(AddressFields {
                zip: "1750-000".into(),
                ..fields()
            }),
            Some("address.zip")
        );
        assert_eq!(
            invalid_field(AddressFields {
                zip: "17500-00A".into(),
                ..fields()
            }),
            Some("address.zip")
        );
    }

    #[test]
    fn addresses_are_compared_by_value() {
        assert_eq!(Address::new(fields()).ok(), Address::new(fields()).ok());
    }
}
