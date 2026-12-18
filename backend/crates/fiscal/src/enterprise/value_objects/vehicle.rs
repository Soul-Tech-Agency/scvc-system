use shared_kernel::DomainError;

pub const VEHICLE_UF_MISSING: &str =
    "A placa {placa} está sem UF. Informe a UF do veículo antes de emitir a nota.";
pub const VEHICLE_UF_INVALID: &str = "A UF da placa {placa} não é uma UF do Brasil.";
pub const VEHICLE_PLATE_INVALID: &str =
    "A placa {placa} não está no formato da nota (7 letras e números).";
pub const VEHICLE_PLATE_BLANK: &str =
    "A placa do ticket está em branco. Corrija o ticket antes de emitir a nota.";
pub const NFE_PLATE_LENGTH: usize = 7;

const STATES: [&str; 27] = [
    "AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB", "PR",
    "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VehicleRole {
    Tractor,
    Trailer,
}

text_enum!(VehicleRole, "vehicles", "Tipo de veículo inválido: use tractor ou trailer.", {
    Tractor => "tractor",
    Trailer => "trailer",
});

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VehicleUf(String);

impl VehicleUf {
    pub fn new(plate: &str, input: &str) -> Result<Self, DomainError> {
        let uf = input.trim().to_ascii_uppercase();
        if STATES.contains(&uf.as_str()) {
            Ok(Self(uf))
        } else {
            Err(DomainError::Invalid {
                field: "vehicles",
                message: VEHICLE_UF_INVALID.replace("{placa}", plate),
            })
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub fn plate_key(plate: &str) -> String {
    plate
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

pub fn uf_missing(plate: &str) -> DomainError {
    DomainError::Rule {
        code: "vehicle_uf_missing",
        message: VEHICLE_UF_MISSING.replace("{placa}", plate),
    }
}

pub fn plate_invalid(plate: &str) -> Option<DomainError> {
    (plate_key(plate).len() != NFE_PLATE_LENGTH).then(|| DomainError::Rule {
        code: "vehicle_plate_invalid",
        message: if plate.trim().is_empty() {
            VEHICLE_PLATE_BLANK.to_string()
        } else {
            VEHICLE_PLATE_INVALID.replace("{placa}", plate)
        },
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteVehicle {
    pub role: VehicleRole,
    pub plate: String,
    pub uf: VehicleUf,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uf_is_one_of_the_twenty_seven_states_in_capitals() {
        assert_eq!(VehicleUf::new("ABC1D23", " sp ").unwrap().as_str(), "SP");
        assert!(
            STATES
                .iter()
                .all(|state| VehicleUf::new("ABC1D23", state).is_ok())
        );
        for wrong in ["", "XX", "SPP", "S"] {
            assert!(matches!(
                VehicleUf::new("ABC1D23", wrong),
                Err(DomainError::Invalid {
                    field: "vehicles",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_plate_key_keeps_only_capital_letters_and_digits() {
        assert_eq!(plate_key("abc-1d23"), "ABC1D23");
        assert_eq!(plate_key(" XYZ 9876 "), "XYZ9876");
    }

    #[test]
    fn a_plate_is_in_the_note_format_with_seven_letters_and_digits() {
        assert!(plate_invalid("ABC-1D23").is_none());
        let Some(DomainError::Rule { code, message }) = plate_invalid("AB-123") else {
            panic!("expected a rule");
        };
        assert_eq!(code, "vehicle_plate_invalid");
        assert_eq!(
            message,
            "A placa AB-123 não está no formato da nota (7 letras e números)."
        );
        assert!(plate_invalid("ABCD12345").is_some());
    }

    #[test]
    fn a_blank_plate_is_named_as_blank_on_the_ticket() {
        for blank in ["", "   "] {
            let Some(DomainError::Rule { code, message }) = plate_invalid(blank) else {
                panic!("expected a rule");
            };
            assert_eq!(code, "vehicle_plate_invalid");
            assert_eq!(
                message,
                "A placa do ticket está em branco. Corrija o ticket antes de emitir a nota."
            );
        }
    }

    #[test]
    fn the_missing_uf_names_the_plate() {
        let DomainError::Rule { code, message } = uf_missing("XYZ-9876") else {
            panic!("expected a rule");
        };
        assert_eq!(code, "vehicle_uf_missing");
        assert_eq!(
            message,
            "A placa XYZ-9876 está sem UF. Informe a UF do veículo antes de emitir a nota."
        );
    }

    #[test]
    fn a_role_round_trips_its_stored_value() {
        for role in VehicleRole::ALL {
            assert_eq!(role.as_str().parse::<VehicleRole>().unwrap(), *role);
        }
        assert!("truck".parse::<VehicleRole>().is_err());
    }
}
