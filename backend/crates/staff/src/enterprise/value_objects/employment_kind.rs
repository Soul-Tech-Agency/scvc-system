use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmploymentKind {
    Registered,
    DayLaborer,
}

impl EmploymentKind {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "registered" => Ok(Self::Registered),
            "day_laborer" => Ok(Self::DayLaborer),
            _ => Err(DomainError::Invalid {
                field: "kind",
                message: "Tipo de funcionário inválido.".to_string(),
            }),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::DayLaborer => "day_laborer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmploymentStatus {
    Active,
    Terminated,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_values() {
        for kind in [EmploymentKind::Registered, EmploymentKind::DayLaborer] {
            assert_eq!(EmploymentKind::parse(kind.as_str()).unwrap(), kind);
        }
    }

    #[test]
    fn rejects_an_unknown_kind_on_its_field() {
        assert!(matches!(
            EmploymentKind::parse("intern"),
            Err(DomainError::Invalid { field: "kind", .. })
        ));
    }
}
