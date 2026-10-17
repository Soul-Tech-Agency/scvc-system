#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WithholdingStatus {
    Withheld,
    Canceled,
    Reverted,
}

text_enum!(WithholdingStatus, "status", "Situação da retenção inválida.", {
    Withheld => "withheld",
    Canceled => "canceled",
    Reverted => "reverted",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(WithholdingStatus);
}
