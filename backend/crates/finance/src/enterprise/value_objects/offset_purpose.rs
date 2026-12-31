#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OffsetPurpose {
    Barter,
    Encontro,
    NotCharged,
    CreditorForgave,
    IntercompanyNotCharged,
    /// ADR 0053 D9: paid with someone else's card, and not paid back.
    PaidByOther,
    /// ADR 0053 D10: what a refund took off the debt between two companies.
    IntercompanyRefund,
    /// FIN-S3: a customer's credit used on a bill of his.
    CreditUse,
    /// N9: part of an advance on a contract taken off a bill of that contract.
    ContractAdvance,
    /// ADR 0042 D9.R: what undoes a title, final once written.
    Reversal,
}

text_enum!(OffsetPurpose, "purpose", "Finalidade da compensação inválida.", {
    Barter => "barter",
    Encontro => "encontro",
    NotCharged => "not_charged",
    CreditorForgave => "creditor_forgave",
    IntercompanyNotCharged => "intercompany_not_charged",
    PaidByOther => "paid_by_other",
    IntercompanyRefund => "intercompany_refund",
    CreditUse => "credit_use",
    ContractAdvance => "contract_advance",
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
