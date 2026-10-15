#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputPurchaseStatus {
    Registered,
    Canceled,
    Reverted,
}

text_enum!(InputPurchaseStatus, "status", "Situação inválida.", {
    Registered => "registered",
    Canceled => "canceled",
    Reverted => "reverted",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(InputPurchaseStatus);
}
