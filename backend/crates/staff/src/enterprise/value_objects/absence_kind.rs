use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbsenceKind {
    /// "Férias"
    Vacation,
    /// "Folga"
    DayOff,
    /// "Falta justificada"
    JustifiedAbsence,
    /// "Falta": only a person says so, never the system.
    Absence,
}

impl AbsenceKind {
    #[cfg(test)]
    pub const ALL: [Self; 4] = [
        Self::Vacation,
        Self::DayOff,
        Self::JustifiedAbsence,
        Self::Absence,
    ];

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "vacation" => Ok(Self::Vacation),
            "day_off" => Ok(Self::DayOff),
            "justified_absence" => Ok(Self::JustifiedAbsence),
            "absence" => Ok(Self::Absence),
            _ => Err(DomainError::Invalid {
                field: "kind",
                message: "Escolha o tipo.".to_string(),
            }),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vacation => "vacation",
            Self::DayOff => "day_off",
            Self::JustifiedAbsence => "justified_absence",
            Self::Absence => "absence",
        }
    }

    /// The other two keep the hours the day expected.
    pub fn expects_nothing(self) -> bool {
        matches!(self, Self::Vacation | Self::DayOff)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_values() {
        for kind in AbsenceKind::ALL {
            assert_eq!(AbsenceKind::parse(kind.as_str()).unwrap(), kind);
        }
        assert!(AbsenceKind::parse("sick").is_err());
    }
}
