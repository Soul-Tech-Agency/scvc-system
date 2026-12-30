#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CorrectionStatus {
    Sending,
    Registered,
    Rejected,
}

text_enum!(CorrectionStatus, "status", "Situação inválida.", {
    Sending => "sending",
    Registered => "registered",
    Rejected => "rejected",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_round_trips_its_stored_text() {
        for value in CorrectionStatus::ALL {
            assert_eq!(value.as_str().parse::<CorrectionStatus>().unwrap(), *value);
        }
    }
}
