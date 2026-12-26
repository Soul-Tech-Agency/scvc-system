/// What a card entry is (ADR 0053 D4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardEntryKind {
    Opening,
    Purchase,
    Charge,
    Credit,
    Carry,
}

text_enum!(CardEntryKind, "kind", "Tipo de lançamento do cartão inválido.", {
    Opening => "opening",
    Purchase => "purchase",
    Charge => "charge",
    Credit => "credit",
    Carry => "carry",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CardEntryKind);
}
