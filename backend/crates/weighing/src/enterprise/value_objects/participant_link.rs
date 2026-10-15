use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticipantLink {
    #[default]
    Unlinked,
    Partner(Uuid),
    OwnStock,
}

impl ParticipantLink {
    pub fn partner_id(&self) -> Option<Uuid> {
        match self {
            ParticipantLink::Partner(partner_id) => Some(*partner_id),
            _ => None,
        }
    }

    pub fn own_stock(&self) -> bool {
        matches!(self, ParticipantLink::OwnStock)
    }

    pub fn is_linked(&self) -> bool {
        !matches!(self, ParticipantLink::Unlinked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_stock_counts_as_linked_and_has_no_partner() {
        assert!(ParticipantLink::OwnStock.is_linked());
        assert!(ParticipantLink::OwnStock.own_stock());
        assert_eq!(ParticipantLink::OwnStock.partner_id(), None);
        assert!(!ParticipantLink::Unlinked.is_linked());
    }

    #[test]
    fn a_partner_link_carries_its_partner() {
        let partner_id = Uuid::now_v7();

        assert_eq!(
            ParticipantLink::Partner(partner_id).partner_id(),
            Some(partner_id)
        );
        assert!(!ParticipantLink::Partner(partner_id).own_stock());
    }
}
