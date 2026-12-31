use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OwnerGroup {
    House,
    ThirdParty,
}

text_enum!(OwnerGroup, "group", "Grupo inválido.", {
    House => "house",
    ThirdParty => "third_party",
});

/// A partner's negative balance is grain owed to the company; the company's own negative owes
/// nobody and is discounted from the house.
pub fn is_owing(owner_id: Option<Uuid>, quantity: i64) -> bool {
    owner_id.is_some() && quantity < 0
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(OwnerGroup);

    #[test]
    fn only_a_partner_below_zero_is_owing() {
        let partner = Some(Uuid::now_v7());

        assert!(is_owing(partner, -1));
        assert!(!is_owing(partner, 0));
        assert!(!is_owing(partner, 1));
        assert!(!is_owing(None, -1));
    }
}
