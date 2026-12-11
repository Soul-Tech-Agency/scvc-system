use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommissionOriginKind {
    Purchase,
    Sale,
    Fixed,
    SaleAllocation,
}

text_enum!(CommissionOriginKind, "origin", "Origem inválida.", {
    Purchase => "purchase",
    Sale => "sale",
    Fixed => "fixed",
    SaleAllocation => "sale_allocation",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommissionOrigin {
    Purchase(Uuid),
    Sale(Uuid),
    Fixed,
    /// ADR 0037 D8: the commission of one share of a sale; the id is the allocation's.
    SaleAllocation(Uuid),
}

impl CommissionOrigin {
    pub fn new(kind: CommissionOriginKind, id: Option<Uuid>) -> Result<Self, DomainError> {
        match (kind, id) {
            (CommissionOriginKind::Purchase, Some(id)) => Ok(Self::Purchase(id)),
            (CommissionOriginKind::Sale, Some(id)) => Ok(Self::Sale(id)),
            (CommissionOriginKind::Fixed, None) => Ok(Self::Fixed),
            (CommissionOriginKind::SaleAllocation, Some(id)) => Ok(Self::SaleAllocation(id)),
            _ => Err(DomainError::Invalid {
                field: "origin_id",
                message: "Origem inválida.".to_string(),
            }),
        }
    }

    pub fn kind(&self) -> CommissionOriginKind {
        match self {
            Self::Purchase(_) => CommissionOriginKind::Purchase,
            Self::Sale(_) => CommissionOriginKind::Sale,
            Self::Fixed => CommissionOriginKind::Fixed,
            Self::SaleAllocation(_) => CommissionOriginKind::SaleAllocation,
        }
    }

    pub fn id(&self) -> Option<Uuid> {
        match self {
            Self::Purchase(id) | Self::Sale(id) | Self::SaleAllocation(id) => Some(*id),
            Self::Fixed => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CommissionOriginKind);

    #[test]
    fn every_origin_comes_back_from_its_kind_and_id() {
        let id = Uuid::now_v7();
        for origin in [
            CommissionOrigin::Purchase(id),
            CommissionOrigin::Sale(id),
            CommissionOrigin::Fixed,
            CommissionOrigin::SaleAllocation(id),
        ] {
            assert_eq!(
                CommissionOrigin::new(origin.kind(), origin.id()).unwrap(),
                origin
            );
        }
    }

    #[test]
    fn only_the_fixed_amount_has_no_delivery() {
        assert!(CommissionOrigin::new(CommissionOriginKind::Fixed, Some(Uuid::now_v7())).is_err());
        assert!(CommissionOrigin::new(CommissionOriginKind::Sale, None).is_err());
        assert!(CommissionOrigin::new(CommissionOriginKind::SaleAllocation, None).is_err());
    }
}
