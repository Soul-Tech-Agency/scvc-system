use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MovementOrigin {
    Manual,
    Ticket(Uuid),
    Purchase(Uuid),
    InputPurchase(Uuid),
    Reversal(Uuid),
}

impl MovementOrigin {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Ticket(_) => "ticket",
            Self::Purchase(_) => "purchase",
            Self::InputPurchase(_) => "input_purchase",
            Self::Reversal(_) => "reversal",
        }
    }

    pub(crate) fn id(&self) -> Option<Uuid> {
        match self {
            Self::Manual => None,
            Self::Ticket(id)
            | Self::Purchase(id)
            | Self::InputPurchase(id)
            | Self::Reversal(id) => Some(*id),
        }
    }

    pub(crate) fn parse(origin: &str, id: Option<Uuid>) -> Result<Self, DomainError> {
        match (origin, id) {
            ("manual", None) => Ok(Self::Manual),
            ("ticket", Some(id)) => Ok(Self::Ticket(id)),
            ("purchase", Some(id)) => Ok(Self::Purchase(id)),
            ("input_purchase", Some(id)) => Ok(Self::InputPurchase(id)),
            ("reversal", Some(id)) => Ok(Self::Reversal(id)),
            _ => Err(DomainError::invalid("origin", "Origem inválida.")),
        }
    }

    pub(crate) fn valid_text(origin: &str) -> bool {
        matches!(
            origin,
            "manual" | "ticket" | "purchase" | "input_purchase" | "reversal"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_origin() {
        let id = Uuid::now_v7();
        for origin in [
            MovementOrigin::Manual,
            MovementOrigin::Ticket(id),
            MovementOrigin::Purchase(id),
            MovementOrigin::InputPurchase(id),
            MovementOrigin::Reversal(id),
        ] {
            assert_eq!(
                MovementOrigin::parse(origin.as_str(), origin.id()).ok(),
                Some(origin)
            );
        }
    }

    #[test]
    fn manual_has_no_id_and_the_others_need_one() {
        assert!(MovementOrigin::parse("manual", Some(Uuid::now_v7())).is_err());
        assert!(MovementOrigin::parse("ticket", None).is_err());
        assert!(MovementOrigin::parse("other", None).is_err());
    }
}
