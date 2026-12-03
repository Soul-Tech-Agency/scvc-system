#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeeExemption {
    Shareholder,
}

text_enum!(FeeExemption, "fee_exemption", "Isenção da taxa inválida.", {
    Shareholder => "shareholder",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(FeeExemption);
}
