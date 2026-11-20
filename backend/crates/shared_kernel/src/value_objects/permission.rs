use std::fmt;

use crate::error::DomainError;

const FIELD: &str = "permission";
const ACTIONS: [&str; 4] = ["create", "read", "update", "delete"];

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Permission(String);

impl Permission {
    pub fn new(value: &str, catalog: &[&str]) -> Result<Self, DomainError> {
        let Some((resource, action)) = value.split_once(':') else {
            return Err(DomainError::invalid(FIELD, "Permissão inválida."));
        };
        if !is_resource(resource) || !ACTIONS.contains(&action) {
            return Err(DomainError::invalid(FIELD, "Permissão inválida."));
        }
        if !catalog.contains(&value) {
            return Err(DomainError::invalid(FIELD, "Permissão desconhecida."));
        }
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn resource(&self) -> &str {
        self.0.split_once(':').map_or("", |(resource, _)| resource)
    }

    pub fn action(&self) -> &str {
        self.0.split_once(':').map_or("", |(_, action)| action)
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_resource(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !value.ends_with('_')
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &[&str] = &["partner:create", "partner:read", "participant_alias:update"];

    fn is_invalid(value: &str) -> bool {
        matches!(
            Permission::new(value, CATALOG),
            Err(DomainError::Invalid {
                field: "permission",
                ..
            })
        )
    }

    #[test]
    fn accepts_permission_in_the_catalog() {
        let permission = Permission::new("partner:create", CATALOG).ok();

        assert_eq!(
            permission.as_ref().map(Permission::as_str),
            Some("partner:create")
        );
        assert_eq!(
            permission.as_ref().map(Permission::resource),
            Some("partner")
        );
        assert_eq!(permission.as_ref().map(Permission::action), Some("create"));
    }

    #[test]
    fn accepts_snake_case_resource() {
        assert!(Permission::new("participant_alias:update", CATALOG).is_ok());
    }

    #[test]
    fn rejects_well_formed_permission_outside_the_catalog() {
        assert!(is_invalid("partner:delete"));
    }

    #[test]
    fn rejects_unknown_action() {
        assert!(is_invalid("partner:purge"));
    }

    #[test]
    fn rejects_missing_separator() {
        assert!(is_invalid("partner"));
    }

    #[test]
    fn rejects_resource_not_in_snake_case() {
        assert!(is_invalid("Partner:read"));
        assert!(is_invalid("participant-alias:read"));
        assert!(is_invalid(":read"));
    }

    #[test]
    fn rejects_extra_segments() {
        assert!(is_invalid("partner:read:all"));
    }
}
