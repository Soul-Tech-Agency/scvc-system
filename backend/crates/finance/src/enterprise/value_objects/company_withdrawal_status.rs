/// `Sold` and `Undone` end it: the grain has a sale, or the exit was undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyWithdrawalStatus {
    Waiting,
    Answered,
    Sold,
    Undone,
}

text_enum!(CompanyWithdrawalStatus, "status", "Situação inválida.", {
    Waiting => "waiting",
    Answered => "answered",
    Sold => "sold",
    Undone => "undone",
});

impl CompanyWithdrawalStatus {
    pub fn is_ended(&self) -> bool {
        matches!(self, Self::Sold | Self::Undone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CompanyWithdrawalStatus);
}
