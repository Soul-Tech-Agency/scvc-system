use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TransferPurpose {
    Purchase,
    Sale,
    Correction,
}

text_enum!(TransferPurpose, "transfer_purpose", "Finalidade da transferência inválida.", {
    Purchase => "purchase",
    Sale => "sale",
    Correction => "correction",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(TransferPurpose);
}
