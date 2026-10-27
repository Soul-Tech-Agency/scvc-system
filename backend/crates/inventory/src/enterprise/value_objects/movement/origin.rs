use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OriginKind {
    Manual,
    Ticket,
    Purchase,
    InputPurchase,
    HarvestClosing,
    FieldApplication,
    Reversal,
}

text_enum!(OriginKind, "origin", "Origem do movimento inválida.", {
    Manual => "manual",
    Ticket => "ticket",
    Purchase => "purchase",
    InputPurchase => "input_purchase",
    HarvestClosing => "harvest_closing",
    FieldApplication => "field_application",
    Reversal => "reversal",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovementOrigin {
    Manual,
    Ticket(Uuid),
    Purchase(Uuid),
    InputPurchase(Uuid),
    HarvestClosing(Uuid),
    FieldApplication(Uuid),
    Reversal(Uuid),
}

impl MovementOrigin {
    pub fn new(kind: OriginKind, id: Option<Uuid>) -> Result<Self, DomainError> {
        match (kind, id) {
            (OriginKind::Manual, None) => Ok(MovementOrigin::Manual),
            (OriginKind::Ticket, Some(id)) => Ok(MovementOrigin::Ticket(id)),
            (OriginKind::Purchase, Some(id)) => Ok(MovementOrigin::Purchase(id)),
            (OriginKind::InputPurchase, Some(id)) => Ok(MovementOrigin::InputPurchase(id)),
            (OriginKind::HarvestClosing, Some(id)) => Ok(MovementOrigin::HarvestClosing(id)),
            (OriginKind::FieldApplication, Some(id)) => Ok(MovementOrigin::FieldApplication(id)),
            (OriginKind::Reversal, Some(id)) => Ok(MovementOrigin::Reversal(id)),
            _ => Err(DomainError::Invalid {
                field: "origin_id",
                message: "A origem manual não tem registro; as outras têm.".to_string(),
            }),
        }
    }

    pub fn kind(&self) -> OriginKind {
        match self {
            MovementOrigin::Manual => OriginKind::Manual,
            MovementOrigin::Ticket(_) => OriginKind::Ticket,
            MovementOrigin::Purchase(_) => OriginKind::Purchase,
            MovementOrigin::InputPurchase(_) => OriginKind::InputPurchase,
            MovementOrigin::HarvestClosing(_) => OriginKind::HarvestClosing,
            MovementOrigin::FieldApplication(_) => OriginKind::FieldApplication,
            MovementOrigin::Reversal(_) => OriginKind::Reversal,
        }
    }

    pub fn id(&self) -> Option<Uuid> {
        match self {
            MovementOrigin::Manual => None,
            MovementOrigin::Ticket(id)
            | MovementOrigin::Purchase(id)
            | MovementOrigin::InputPurchase(id)
            | MovementOrigin::HarvestClosing(id)
            | MovementOrigin::FieldApplication(id)
            | MovementOrigin::Reversal(id) => Some(*id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_manual_origin_has_no_record() {
        let id = Uuid::now_v7();

        assert_eq!(
            MovementOrigin::new(OriginKind::Manual, None).unwrap(),
            MovementOrigin::Manual
        );
        assert_eq!(
            MovementOrigin::new(OriginKind::Ticket, Some(id)).unwrap(),
            MovementOrigin::Ticket(id)
        );
        assert!(MovementOrigin::new(OriginKind::Manual, Some(id)).is_err());
        assert!(MovementOrigin::new(OriginKind::Reversal, None).is_err());
    }

    #[test]
    fn every_origin_kind_round_trips_through_its_stored_value() {
        assert_eq!(OriginKind::ALL.len(), 7);
        for kind in OriginKind::ALL {
            assert_eq!(kind.as_str().parse::<OriginKind>().unwrap(), *kind);
        }
    }

    #[test]
    fn splits_into_the_stored_columns() {
        let id = Uuid::now_v7();

        for origin in [
            MovementOrigin::Manual,
            MovementOrigin::Ticket(id),
            MovementOrigin::Purchase(id),
            MovementOrigin::InputPurchase(id),
            MovementOrigin::HarvestClosing(id),
            MovementOrigin::FieldApplication(id),
            MovementOrigin::Reversal(id),
        ] {
            let stored = origin.kind().as_str().parse::<OriginKind>().unwrap();
            assert_eq!(MovementOrigin::new(stored, origin.id()).unwrap(), origin);
        }
    }
}
