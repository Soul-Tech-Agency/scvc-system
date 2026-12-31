/// What the company's grain left for, when it was no sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithdrawalPurpose {
    OwnUse,
    Donation,
    Sample,
    Other,
}

text_enum!(WithdrawalPurpose, "purpose", "Escolha para que o grão saiu.", {
    OwnUse => "own_use",
    Donation => "donation",
    Sample => "sample",
    Other => "other",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(WithdrawalPurpose);
}
