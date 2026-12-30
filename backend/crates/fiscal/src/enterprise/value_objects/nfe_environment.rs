use shared_kernel::DomainError;

pub const PRODUCTION_CLOSED: &str = "A emissão de notas em produção ainda não está liberada neste sistema. Use o ambiente de homologação.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NfeEnvironment {
    Homologation,
    Production,
}

text_enum!(NfeEnvironment, "environment", "Ambiente inválido: use homologation ou production.", {
    Homologation => "homologation",
    Production => "production",
});

impl NfeEnvironment {
    pub fn require_open(self) -> Result<(), DomainError> {
        match self {
            Self::Homologation => Ok(()),
            Self::Production => Err(DomainError::Rule {
                code: "production_issuing_closed",
                message: PRODUCTION_CLOSED.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_values() {
        for environment in NfeEnvironment::ALL {
            assert_eq!(
                environment.as_str().parse::<NfeEnvironment>().unwrap(),
                *environment
            );
        }
        assert!("producao".parse::<NfeEnvironment>().is_err());
    }

    #[test]
    fn only_homologation_is_open() {
        assert!(NfeEnvironment::Homologation.require_open().is_ok());
        assert!(matches!(
            NfeEnvironment::Production.require_open(),
            Err(DomainError::Rule { code: "production_issuing_closed", message })
                if message == PRODUCTION_CLOSED
        ));
    }
}
