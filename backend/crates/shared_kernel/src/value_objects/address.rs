use crate::error::DomainError;

const STATES: [&str; 27] = [
    "AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB", "PR",
    "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO",
];
const CITY_CODE_LENGTH: usize = 7;
const ZIP_LENGTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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

impl Address {
    pub fn new(fields: AddressFields) -> Result<Self, DomainError> {
        let street = required(&fields.street, "street", "Informe a rua.")?;
        let number = required(&fields.number, "number", "Informe o número.")?;
        let district = required(&fields.district, "district", "Informe o bairro.")?;
        let city = required(&fields.city, "city", "Informe a cidade.")?;
        let complement = fields
            .complement
            .map(|complement| complement.trim().to_string())
            .filter(|complement| !complement.is_empty());

        let city_code = fields.city_code.trim().to_string();
        if !is_digits(&city_code, CITY_CODE_LENGTH) {
            return Err(invalid(
                "city_code",
                "Código IBGE do município inválido: informe 7 dígitos.",
            ));
        }

        let state = fields.state.trim().to_ascii_uppercase();
        if !STATES.contains(&state.as_str()) {
            return Err(invalid("state", "UF inválida."));
        }

        let zip: String = fields
            .zip
            .chars()
            .filter(|character| !matches!(character, '-' | '.' | ' '))
            .collect();
        if !is_digits(&zip, ZIP_LENGTH) {
            return Err(invalid("zip", "CEP inválido: informe 8 dígitos."));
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

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn required(value: &str, field: &'static str, message: &str) -> Result<String, DomainError> {
    let value = value.trim();

    if value.is_empty() {
        return Err(invalid(field, message));
    }

    Ok(value.to_string())
}

fn is_digits(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> AddressFields {
        AddressFields {
            street: "Rua das Flores".to_string(),
            number: "123".to_string(),
            complement: Some("Sala 2".to_string()),
            district: "Centro".to_string(),
            city: "Bauru".to_string(),
            city_code: "3506003".to_string(),
            state: "SP".to_string(),
            zip: "17010-000".to_string(),
        }
    }

    fn assert_invalid(fields: AddressFields, expected: &str) {
        match Address::new(fields) {
            Err(DomainError::Invalid { field, .. }) => assert_eq!(field, expected),
            other => panic!("expected invalid {expected}, got {other:?}"),
        }
    }

    #[test]
    fn accepts_a_complete_address() {
        let address = Address::new(fields()).unwrap();

        assert_eq!(address.street(), "Rua das Flores");
        assert_eq!(address.number(), "123");
        assert_eq!(address.complement(), Some("Sala 2"));
        assert_eq!(address.district(), "Centro");
        assert_eq!(address.city(), "Bauru");
        assert_eq!(address.city_code(), "3506003");
        assert_eq!(address.state(), "SP");
        assert_eq!(address.zip(), "17010000");
    }

    #[test]
    fn complement_is_optional() {
        let address = Address::new(AddressFields {
            complement: None,
            ..fields()
        })
        .unwrap();

        assert_eq!(address.complement(), None);
    }

    #[test]
    fn blank_complement_becomes_none() {
        let address = Address::new(AddressFields {
            complement: Some("   ".to_string()),
            ..fields()
        })
        .unwrap();

        assert_eq!(address.complement(), None);
    }

    #[test]
    fn trims_the_text_fields() {
        let address = Address::new(AddressFields {
            street: "  Rua das Flores ".to_string(),
            ..fields()
        })
        .unwrap();

        assert_eq!(address.street(), "Rua das Flores");
    }

    #[test]
    fn rejects_blank_required_fields() {
        assert_invalid(
            AddressFields {
                street: " ".to_string(),
                ..fields()
            },
            "street",
        );
        assert_invalid(
            AddressFields {
                number: String::new(),
                ..fields()
            },
            "number",
        );
        assert_invalid(
            AddressFields {
                district: String::new(),
                ..fields()
            },
            "district",
        );
        assert_invalid(
            AddressFields {
                city: String::new(),
                ..fields()
            },
            "city",
        );
    }

    #[test]
    fn rejects_a_city_code_without_seven_digits() {
        assert_invalid(
            AddressFields {
                city_code: "350600".to_string(),
                ..fields()
            },
            "city_code",
        );
        assert_invalid(
            AddressFields {
                city_code: "350600A".to_string(),
                ..fields()
            },
            "city_code",
        );
    }

    #[test]
    fn uppercases_the_state() {
        let address = Address::new(AddressFields {
            state: "sp".to_string(),
            ..fields()
        })
        .unwrap();

        assert_eq!(address.state(), "SP");
    }

    #[test]
    fn rejects_an_unknown_state() {
        assert_invalid(
            AddressFields {
                state: "XX".to_string(),
                ..fields()
            },
            "state",
        );
    }

    #[test]
    fn accepts_each_of_the_twenty_seven_states() {
        let states = [
            "AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA",
            "PB", "PR", "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO",
        ];

        assert_eq!(states.len(), 27);
        for state in states {
            let address = Address::new(AddressFields {
                state: state.to_string(),
                ..fields()
            })
            .unwrap();

            assert_eq!(address.state(), state);
        }
    }

    #[test]
    fn trims_the_state_and_the_city_code() {
        let address = Address::new(AddressFields {
            state: " sp ".to_string(),
            city_code: " 3506003 ".to_string(),
            ..fields()
        })
        .unwrap();

        assert_eq!(address.state(), "SP");
        assert_eq!(address.city_code(), "3506003");
    }

    #[test]
    fn keeps_the_zip_without_the_mask() {
        for zip in ["17010000", "17010-000", "17.010-000", " 17010 000 "] {
            let address = Address::new(AddressFields {
                zip: zip.to_string(),
                ..fields()
            })
            .unwrap();

            assert_eq!(address.zip(), "17010000", "{zip}");
        }
    }

    #[test]
    fn rejects_an_empty_state_city_code_and_zip() {
        assert_invalid(
            AddressFields {
                state: String::new(),
                ..fields()
            },
            "state",
        );
        assert_invalid(
            AddressFields {
                city_code: String::new(),
                ..fields()
            },
            "city_code",
        );
        assert_invalid(
            AddressFields {
                zip: String::new(),
                ..fields()
            },
            "zip",
        );
    }

    #[test]
    fn rejects_a_city_code_above_seven_digits() {
        assert_invalid(
            AddressFields {
                city_code: "35060030".to_string(),
                ..fields()
            },
            "city_code",
        );
    }

    #[test]
    fn rejects_a_zip_above_eight_digits() {
        assert_invalid(
            AddressFields {
                zip: "170100000".to_string(),
                ..fields()
            },
            "zip",
        );
    }

    #[test]
    fn addresses_with_the_same_data_are_equal_even_when_written_differently() {
        let masked = Address::new(fields()).unwrap();
        let loose = Address::new(AddressFields {
            street: " Rua das Flores ".to_string(),
            state: "sp".to_string(),
            zip: "17010000".to_string(),
            ..fields()
        })
        .unwrap();

        assert_eq!(masked, loose);
    }

    #[test]
    fn error_messages_are_in_pt_br() {
        match Address::new(AddressFields {
            state: "XX".to_string(),
            ..fields()
        }) {
            Err(DomainError::Invalid { message, .. }) => assert_eq!(message, "UF inválida."),
            other => panic!("expected invalid state, got {other:?}"),
        }
    }

    #[test]
    fn rejects_a_zip_without_eight_digits() {
        assert_invalid(
            AddressFields {
                zip: "1701-000".to_string(),
                ..fields()
            },
            "zip",
        );
        assert_invalid(
            AddressFields {
                zip: "17010-00A".to_string(),
                ..fields()
            },
            "zip",
        );
    }
}
