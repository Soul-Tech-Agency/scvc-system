use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LoginCodePurpose {
    SignUp,
    Login,
    ContactChange,
    CompanyPurge,
}

text_enum!(LoginCodePurpose, "login_code_purpose", "Finalidade do código inválida.", {
    SignUp => "sign_up",
    Login => "login",
    ContactChange => "contact_change",
    CompanyPurge => "company_purge",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(LoginCodePurpose);
}
