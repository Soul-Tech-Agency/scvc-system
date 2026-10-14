use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Owner,
    Restricted,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Restricted => "restricted",
        }
    }
}

impl FromStr for Role {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "owner" => Ok(Role::Owner),
            "restricted" => Ok(Role::Restricted),
            _ => Err(DomainError::Invalid {
                field: "role",
                message: "Papel inválido.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_stored_as_snake_case_text() {
        assert_eq!(Role::Owner.as_str(), "owner");
        assert_eq!(Role::Restricted.as_str(), "restricted");
    }

    #[test]
    fn round_trips_through_its_text() {
        for role in [Role::Owner, Role::Restricted] {
            assert_eq!(role.as_str().parse::<Role>().unwrap(), role);
        }
    }

    #[test]
    fn rejects_an_unknown_role() {
        assert!(matches!(
            "admin".parse::<Role>(),
            Err(DomainError::Invalid { field: "role", .. })
        ));
    }
}
