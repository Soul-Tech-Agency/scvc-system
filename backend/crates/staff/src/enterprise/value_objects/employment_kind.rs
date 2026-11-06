use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmploymentKind {
    Registered,
    DayLaborer,
    /// "PJ": a contractor paid through his company.
    Contractor,
}

impl EmploymentKind {
    #[cfg(test)]
    pub const ALL: [Self; 3] = [Self::Registered, Self::DayLaborer, Self::Contractor];

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "registered" => Ok(Self::Registered),
            "day_laborer" => Ok(Self::DayLaborer),
            "contractor" => Ok(Self::Contractor),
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
            Self::Contractor => "contractor",
        }
    }

    /// Registrado and PJ get a fixed monthly salary; a Diarista is paid per day worked.
    pub fn has_fixed_salary(self) -> bool {
        matches!(self, Self::Registered | Self::Contractor)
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
        for kind in EmploymentKind::ALL {
            assert_eq!(EmploymentKind::parse(kind.as_str()).unwrap(), kind);
        }
    }

    #[test]
    fn only_registered_and_contractor_have_a_fixed_salary() {
        assert!(EmploymentKind::Registered.has_fixed_salary());
        assert!(EmploymentKind::Contractor.has_fixed_salary());
        assert!(!EmploymentKind::DayLaborer.has_fixed_salary());
        assert_eq!(
            EmploymentKind::parse("contractor").unwrap(),
            EmploymentKind::Contractor
        );
    }

    #[test]
    fn rejects_an_unknown_kind_on_its_field() {
        assert!(matches!(
            EmploymentKind::parse("intern"),
            Err(DomainError::Invalid { field: "kind", .. })
        ));
    }
}
