#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OffsetPurpose {
    Barter,
    Encontro,
    NotCharged,
    CreditorForgave,
    IntercompanyNotCharged,
    Reversal,
}

text_enum!(OffsetPurpose, "purpose", "Finalidade da compensação inválida.", {
    Barter => "barter",
    Encontro => "encontro",
    NotCharged => "not_charged",
    CreditorForgave => "creditor_forgave",
    IntercompanyNotCharged => "intercompany_not_charged",
    Reversal => "reversal",
});

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(OffsetPurpose);

    #[test]
    fn the_withdrawn_waiver_name_is_not_a_purpose() {
        assert!(OffsetPurpose::from_text("waiver").is_none());
    }
}
