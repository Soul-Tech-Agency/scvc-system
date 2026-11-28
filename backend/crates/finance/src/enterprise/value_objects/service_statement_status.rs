#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceStatementStatus {
    Confirmed,
    Reversed,
}

text_enum!(ServiceStatementStatus, "status", "Situação da medição inválida.", {
    Confirmed => "confirmed",
    Reversed => "reversed",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(ServiceStatementStatus);
}
