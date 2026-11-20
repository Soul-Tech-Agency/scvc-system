use std::fmt;
use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    Owner,
    Restricted,
}

impl Role {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Restricted => "restricted",
        }
    }
}

impl FromStr for Role {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "owner" => Ok(Self::Owner),
            "restricted" => Ok(Self::Restricted),
            _ => Err(DomainError::invalid("role", "Papel inválido.")),
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_stored_text() {
        for role in [Role::Owner, Role::Restricted] {
            assert_eq!(Role::from_str(role.as_str()).ok(), Some(role));
        }
    }

    #[test]
    fn stores_owner_and_restricted() {
        assert_eq!(Role::Owner.as_str(), "owner");
        assert_eq!(Role::Restricted.as_str(), "restricted");
    }

    #[test]
    fn rejects_unknown_text() {
        assert!(matches!(
            Role::from_str("admin"),
            Err(DomainError::Invalid { field: "role", .. })
        ));
    }
}
