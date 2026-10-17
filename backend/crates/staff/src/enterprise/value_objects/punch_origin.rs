use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PunchOrigin {
    Employee,
    Manager,
}

impl PunchOrigin {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "employee" => Ok(Self::Employee),
            "manager" => Ok(Self::Manager),
            _ => Err(DomainError::Invalid {
                field: "origin",
                message: "Origem da marcação inválida.".to_string(),
            }),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Employee => "employee",
            Self::Manager => "manager",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_values() {
        for origin in [PunchOrigin::Employee, PunchOrigin::Manager] {
            assert_eq!(PunchOrigin::parse(origin.as_str()).unwrap(), origin);
        }
        assert!(PunchOrigin::parse("phone").is_err());
    }
}
