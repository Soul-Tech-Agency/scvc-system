#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurplusStatus {
    Requested,
    Recorded,
    Rejected,
}

text_enum!(SurplusStatus, "surplus_status", "Situação da sobra inválida: use requested, recorded ou rejected.", {
    Requested => "requested",
    Recorded => "recorded",
    Rejected => "rejected",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(SurplusStatus);
}
