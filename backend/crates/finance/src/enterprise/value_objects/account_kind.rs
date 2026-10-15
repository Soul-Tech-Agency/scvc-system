#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountKind {
    Bank,
    Cash,
}

text_enum!(AccountKind, "kind", "Tipo de conta inválido.", {
    Bank => "bank",
    Cash => "cash",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(AccountKind);
}
