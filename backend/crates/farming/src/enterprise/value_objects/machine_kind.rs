#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineKind {
    Tractor,
    Harvester,
    Sprayer,
    Planter,
    Truck,
    Other,
}

text_enum!(MachineKind, "kind", "Tipo de máquina inválido.", {
    Tractor => "tractor",
    Harvester => "harvester",
    Sprayer => "sprayer",
    Planter => "planter",
    Truck => "truck",
    Other => "other",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_round_trips_through_its_stored_value() {
        assert_eq!(MachineKind::ALL.len(), 6);
        for kind in MachineKind::ALL {
            assert_eq!(kind.as_str().parse::<MachineKind>().unwrap(), *kind);
        }
    }
}
