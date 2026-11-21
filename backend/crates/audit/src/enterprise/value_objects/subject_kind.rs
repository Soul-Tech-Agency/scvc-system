use std::fmt;
use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SubjectKind {
    User,
    Partner,
    Company,
}

impl SubjectKind {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Partner => "partner",
            Self::Company => "company",
        }
    }
}

impl FromStr for SubjectKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "user" => Ok(Self::User),
            "partner" => Ok(Self::Partner),
            "company" => Ok(Self::Company),
            _ => Err(DomainError::invalid("kind", "Tipo de titular inválido.")),
        }
    }
}

impl fmt::Display for SubjectKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_text() {
        for kind in [
            SubjectKind::User,
            SubjectKind::Partner,
            SubjectKind::Company,
        ] {
            assert_eq!(kind.as_str().parse::<SubjectKind>().unwrap(), kind);
        }
        assert!("member".parse::<SubjectKind>().is_err());
    }
}
