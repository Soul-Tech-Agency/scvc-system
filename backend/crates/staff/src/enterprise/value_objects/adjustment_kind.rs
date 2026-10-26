use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdjustmentKind {
    Add,
    Change,
    Disregard,
}

impl AdjustmentKind {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "add" => Ok(Self::Add),
            "change" => Ok(Self::Change),
            "disregard" => Ok(Self::Disregard),
            _ => Err(DomainError::Invalid {
                field: "kind",
                message: "Tipo de ajuste inválido.".to_string(),
            }),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Change => "change",
            Self::Disregard => "disregard",
        }
    }

    pub fn marks_adjusted(self) -> bool {
        matches!(self, Self::Add | Self::Change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_values() {
        for kind in [
            AdjustmentKind::Add,
            AdjustmentKind::Change,
            AdjustmentKind::Disregard,
        ] {
            assert_eq!(AdjustmentKind::parse(kind.as_str()).unwrap(), kind);
        }
        assert!(AdjustmentKind::parse("remove").is_err());
    }

    #[test]
    fn only_adding_and_changing_mark_a_punch_adjusted() {
        assert!(AdjustmentKind::Add.marks_adjusted());
        assert!(AdjustmentKind::Change.marks_adjusted());
        assert!(!AdjustmentKind::Disregard.marks_adjusted());
    }
}
