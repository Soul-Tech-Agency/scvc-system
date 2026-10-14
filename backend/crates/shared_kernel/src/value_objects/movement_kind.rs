use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum MovementKind {
    Entry,
    Exit,
    Transfer,
    Adjustment,
    Loss,
    Reversal,
}

text_enum!(MovementKind, "movement_kind", "Tipo de movimentação inválido.", {
    Entry => "entry",
    Exit => "exit",
    Transfer => "transfer",
    Adjustment => "adjustment",
    Loss => "loss",
    Reversal => "reversal",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(MovementKind);
}
