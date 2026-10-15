#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContractKind {
    Purchase,
    Sale,
}

text_enum!(ContractKind, "kind", "Tipo de contrato inválido.", {
    Purchase => "purchase",
    Sale => "sale",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ContractKind);
}
