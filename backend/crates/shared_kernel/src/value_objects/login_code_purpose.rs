use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LoginCodePurpose {
    SignUp,
    Login,
    ContactChange,
    CompanyPurge,
    UserPurge,
}

text_enum!(LoginCodePurpose, "purpose", "Finalidade do código inválida.", {
    SignUp => "sign_up",
    Login => "login",
    ContactChange => "contact_change",
    CompanyPurge => "company_purge",
    UserPurge => "user_purge",
});

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use crate::error::DomainError;

    fn all() -> [(LoginCodePurpose, &'static str); 5] {
        [
            (LoginCodePurpose::SignUp, "sign_up"),
            (LoginCodePurpose::Login, "login"),
            (LoginCodePurpose::ContactChange, "contact_change"),
            (LoginCodePurpose::CompanyPurge, "company_purge"),
            (LoginCodePurpose::UserPurge, "user_purge"),
        ]
    }

    #[test]
    fn as_str_gives_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(value.as_str(), text);
        }
    }

    #[test]
    fn parses_every_stored_text() {
        for (value, text) in all() {
            assert_eq!(LoginCodePurpose::from_str(text).ok(), Some(value));
        }
    }

    #[test]
    fn serializes_as_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(
                serde_json::to_value(value).ok(),
                Some(serde_json::json!(text))
            );
        }
    }

    #[test]
    fn rejects_unknown_text() {
        assert!(matches!(
            LoginCodePurpose::from_str("unknown"),
            Err(DomainError::Invalid {
                field: "purpose",
                ..
            })
        ));
    }

    #[test]
    fn deserializes_from_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(
                serde_json::from_value::<LoginCodePurpose>(serde_json::json!(text)).ok(),
                Some(value)
            );
        }
    }

    #[test]
    fn display_gives_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(value.to_string(), text);
        }
    }
}
