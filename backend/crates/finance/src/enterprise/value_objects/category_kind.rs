#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CategoryKind {
    Expense,
    Income,
}

text_enum!(CategoryKind, "kind", "Tipo de categoria inválido.", {
    Expense => "expense",
    Income => "income",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CategoryKind);
}
