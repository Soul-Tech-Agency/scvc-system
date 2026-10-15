#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstallmentStatus {
    Open,
    Partial,
    Settled,
}

text_enum!(InstallmentStatus, "status", "Situação inválida.", {
    Open => "open",
    Partial => "partial",
    Settled => "settled",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(InstallmentStatus);
}
