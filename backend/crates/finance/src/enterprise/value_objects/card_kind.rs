#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardKind {
    Debit,
    Credit,
}

text_enum!(CardKind, "kind", "Tipo de cartão inválido.", {
    Debit => "debit",
    Credit => "credit",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CardKind);
}
