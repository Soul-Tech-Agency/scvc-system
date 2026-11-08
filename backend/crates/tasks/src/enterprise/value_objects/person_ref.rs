use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PersonRef {
    Member(Uuid),
    Employee(Uuid),
}

impl PersonRef {
    pub fn restore(user_id: Option<Uuid>, partner_id: Option<Uuid>) -> Result<Self, DomainError> {
        match (user_id, partner_id) {
            (Some(user_id), None) => Ok(Self::Member(user_id)),
            (None, Some(partner_id)) => Ok(Self::Employee(partner_id)),
            _ => Err(DomainError::Invalid {
                field: "responsibles",
                message: "Responsável sem membro ou funcionário.".to_string(),
            }),
        }
    }

    #[cfg(test)]
    pub fn members(user_ids: &[Uuid]) -> Vec<Self> {
        user_ids.iter().copied().map(Self::Member).collect()
    }

    pub fn kind(self) -> &'static str {
        match self {
            Self::Member(_) => "member",
            Self::Employee(_) => "employee",
        }
    }

    pub fn id(self) -> Uuid {
        match self {
            Self::Member(id) | Self::Employee(id) => id,
        }
    }

    pub fn user_id(self) -> Option<Uuid> {
        match self {
            Self::Member(id) => Some(id),
            Self::Employee(_) => None,
        }
    }

    pub fn partner_id(self) -> Option<Uuid> {
        match self {
            Self::Member(_) => None,
            Self::Employee(id) => Some(id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Me {
    pub user_id: Uuid,
    pub partner_id: Option<Uuid>,
}

impl Me {
    pub fn is(&self, person: PersonRef) -> bool {
        match person {
            PersonRef::Member(id) => id == self.user_id,
            PersonRef::Employee(id) => Some(id) == self.partner_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_row_names_exactly_one_person() {
        let (user, partner) = (Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(
            PersonRef::restore(Some(user), None).unwrap(),
            PersonRef::Member(user)
        );
        assert_eq!(
            PersonRef::restore(None, Some(partner)).unwrap(),
            PersonRef::Employee(partner)
        );
        assert!(PersonRef::restore(Some(user), Some(partner)).is_err());
        assert!(PersonRef::restore(None, None).is_err());
    }

    #[test]
    fn an_employee_reference_has_no_user_id() {
        let partner = Uuid::now_v7();

        assert_eq!(PersonRef::Employee(partner).user_id(), None);
        assert_eq!(PersonRef::Employee(partner).kind(), "employee");
        assert_eq!(PersonRef::Member(partner).kind(), "member");
    }

    #[test]
    fn the_caller_is_his_member_reference_or_the_employee_linked_to_him() {
        let (luiz, partner, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let linked = Me {
            user_id: luiz,
            partner_id: Some(partner),
        };
        let unlinked = Me {
            user_id: luiz,
            partner_id: None,
        };

        assert!(linked.is(PersonRef::Member(luiz)));
        assert!(linked.is(PersonRef::Employee(partner)));
        assert!(!linked.is(PersonRef::Employee(other)));
        assert!(!unlinked.is(PersonRef::Employee(partner)));
        assert!(unlinked.is(PersonRef::Member(luiz)));
    }
}
