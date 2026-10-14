use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CompanyKind {
    Farm,
    GrainMerchant,
}

text_enum!(CompanyKind, "company_kind", "Tipo de companhia inválido.", {
    Farm => "farm",
    GrainMerchant => "grain_merchant",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CompanyKind);
}
