use crate::error::DomainError;

const ACTIONS: [&str; 6] = ["create", "read", "update", "delete", "use", "watch"];

/// Permissions only an owner may grant to a member (ADR 0025 D1.2). Integration keys never carry
/// them. Removing one stays open to whoever may update the member, since it narrows access.
pub const OWNER_GRANTED_PERMISSIONS: &[&str] = &["shared_account:use"];

/// Permission prefixes an integration key never holds (ADR 0033 D8.1, B11): cameras and their
/// recordings are reached only by members.
pub const KEY_FORBIDDEN_PERMISSION_PREFIXES: &[&str] = &["camera:", "camera_recording:"];

pub const PAYROLL_READ: &str = "payroll:read";
pub const PAYROLL_SUMMARY_READ: &str = "payroll_summary:read";

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Permission(String);

impl Permission {
    pub fn new(value: &str, catalog: &[&str]) -> Result<Self, DomainError> {
        if !has_valid_format(value) {
            return Err(invalid("Permissão inválida."));
        }

        if !catalog.contains(&value) {
            return Err(invalid("Permissão desconhecida."));
        }

        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "permission",
        message: message.to_string(),
    }
}

fn has_valid_format(value: &str) -> bool {
    let Some((resource, action)) = value.split_once(':') else {
        return false;
    };

    let mut characters = resource.chars();
    let starts_with_letter = characters
        .next()
        .is_some_and(|character| character.is_ascii_lowercase());

    starts_with_letter
        && characters.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
        && ACTIONS.contains(&action)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &[&str] = &["partner:create", "partner:read", "participant_alias:update"];

    fn assert_invalid(value: &str, message: &str) {
        match Permission::new(value, CATALOG) {
            Err(DomainError::Invalid {
                field: "permission",
                message: actual,
            }) => assert_eq!(actual, message, "{value}"),
            other => panic!("{value} should be invalid, got {other:?}"),
        }
    }

    #[test]
    fn the_payroll_permission_has_the_catalog_format() {
        assert_eq!(PAYROLL_READ, "payroll:read");
        assert_eq!(
            Permission::new(PAYROLL_READ, &[PAYROLL_READ])
                .unwrap()
                .as_str(),
            "payroll:read"
        );
    }

    #[test]
    fn the_payroll_summary_permission_has_the_catalog_format() {
        assert_eq!(PAYROLL_SUMMARY_READ, "payroll_summary:read");
        assert_eq!(
            Permission::new(PAYROLL_SUMMARY_READ, &[PAYROLL_SUMMARY_READ])
                .unwrap()
                .as_str(),
            "payroll_summary:read"
        );
    }

    #[test]
    fn accepts_a_permission_in_the_catalog() {
        assert_eq!(
            Permission::new("partner:create", CATALOG).unwrap().as_str(),
            "partner:create"
        );
        assert_eq!(
            Permission::new("participant_alias:update", CATALOG)
                .unwrap()
                .as_str(),
            "participant_alias:update"
        );
    }

    #[test]
    fn rejects_a_well_formed_permission_outside_the_catalog() {
        assert_invalid("partner:delete", "Permissão desconhecida.");
    }

    #[test]
    fn rejects_an_unknown_action() {
        assert_invalid("partner:purge", "Permissão inválida.");
    }

    #[test]
    fn rejects_a_value_without_action() {
        assert_invalid("partner", "Permissão inválida.");
        assert_invalid("partner:", "Permissão inválida.");
    }

    #[test]
    fn rejects_a_resource_that_is_not_snake_case() {
        assert_invalid("Partner:read", "Permissão inválida.");
        assert_invalid("participant-alias:read", "Permissão inválida.");
        assert_invalid(":read", "Permissão inválida.");
        assert_invalid("1partner:read", "Permissão inválida.");
    }

    #[test]
    fn rejects_extra_parts() {
        assert_invalid("partner:read:all", "Permissão inválida.");
    }

    #[test]
    fn rejects_an_action_in_another_case_or_with_spaces() {
        assert_invalid("partner:Read", "Permissão inválida.");
        assert_invalid("partner:read ", "Permissão inválida.");
        assert_invalid(" partner:read", "Permissão inválida.");
    }

    #[test]
    fn accepts_each_of_the_four_actions() {
        let catalog = [
            "partner:create",
            "partner:read",
            "partner:update",
            "partner:delete",
        ];

        for permission in catalog {
            assert_eq!(
                Permission::new(permission, &catalog).unwrap().as_str(),
                permission
            );
        }
    }

    #[test]
    fn accepts_the_use_action_of_the_shared_account_permission() {
        let catalog = ["shared_account:use"];

        assert_eq!(
            Permission::new("shared_account:use", &catalog)
                .unwrap()
                .as_str(),
            "shared_account:use"
        );
        assert_invalid("partner:Use", "Permissão inválida.");
    }

    #[test]
    fn accepts_the_watch_action_of_the_camera_permission() {
        let catalog = ["camera:watch"];

        assert_eq!(
            Permission::new("camera:watch", &catalog).unwrap().as_str(),
            "camera:watch"
        );
        assert_invalid("partner:Watch", "Permissão inválida.");
    }

    #[test]
    fn the_watch_action_is_only_valid_for_what_the_catalog_lists() {
        assert_invalid("camera:watch", "Permissão desconhecida.");
        assert_invalid("camera: watch", "Permissão inválida.");
        assert_invalid("Camera:watch", "Permissão inválida.");
        assert_invalid("camera:WATCH", "Permissão inválida.");
        assert_invalid(" camera:watch", "Permissão inválida.");
    }

    #[test]
    fn a_permission_that_is_not_in_canonical_form_never_starts_with_a_forbidden_prefix() {
        for value in ["Camera:read", " camera:read", "CAMERA:read", "camera :read"] {
            assert!(Permission::new(value, &[value]).is_err(), "{value}");
        }
        let accepted = Permission::new("cameraman:read", &["cameraman:read"]).unwrap();
        assert!(
            !KEY_FORBIDDEN_PERMISSION_PREFIXES
                .iter()
                .any(|prefix| accepted.as_str().starts_with(prefix))
        );
    }

    #[test]
    fn the_owner_granted_permissions_have_the_catalog_format() {
        for permission in OWNER_GRANTED_PERMISSIONS {
            assert!(Permission::new(permission, OWNER_GRANTED_PERMISSIONS).is_ok());
        }
    }

    #[test]
    fn the_key_forbidden_prefixes_are_resources_of_the_catalog_format() {
        for prefix in KEY_FORBIDDEN_PERMISSION_PREFIXES {
            let permission = format!("{prefix}read");
            assert!(Permission::new(&permission, &[permission.as_str()]).is_ok());
        }
    }

    #[test]
    fn rejects_everything_against_an_empty_catalog() {
        assert!(matches!(
            Permission::new("partner:read", &[]),
            Err(DomainError::Invalid {
                field: "permission",
                ..
            })
        ));
    }

    #[test]
    fn permissions_with_the_same_value_are_equal() {
        assert_eq!(
            Permission::new("partner:read", CATALOG).unwrap(),
            Permission::new("partner:read", CATALOG).unwrap()
        );
    }
}
