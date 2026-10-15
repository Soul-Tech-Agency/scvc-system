#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommercialStatus {
    Pending,
    Priced,
    Canceled,
    Reverted,
}

text_enum!(CommercialStatus, "status", "Situação inválida.", {
    Pending => "pending",
    Priced => "priced",
    Canceled => "canceled",
    Reverted => "reverted",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CommercialStatus);
}
