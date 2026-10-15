#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FreightTerms {
    Cif,
    Fob,
}

text_enum!(FreightTerms, "terms", "Modalidade de frete inválida.", {
    Cif => "cif",
    Fob => "fob",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(FreightTerms);
}
