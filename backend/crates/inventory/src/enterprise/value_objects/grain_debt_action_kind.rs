#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrainDebtActionKind {
    Charge,
    Waive,
    Offset,
}

text_enum!(GrainDebtActionKind, "kind", "Ação da dívida de grão inválida.", {
    Charge => "charge",
    Waive => "waive",
    Offset => "offset",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_round_trips_through_its_stored_value() {
        for kind in GrainDebtActionKind::ALL {
            assert_eq!(kind.as_str().parse::<GrainDebtActionKind>().unwrap(), *kind);
        }
        assert!("shareholder_charge".parse::<GrainDebtActionKind>().is_err());
    }
}
