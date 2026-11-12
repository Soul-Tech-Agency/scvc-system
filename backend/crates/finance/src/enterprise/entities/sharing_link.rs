use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

pub const SELF_LINK: &str = "Escolha outra companhia.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkRemoval {
    pub removed_by: Uuid,
    pub removed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharingLinkData {
    pub id: Uuid,
    pub low_company_id: Uuid,
    pub high_company_id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub removal: Option<LinkRemoval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharingLink {
    data: SharingLinkData,
}

impl SharingLink {
    pub fn new(
        active_company_id: Uuid,
        other_company_id: Uuid,
        created_by: Uuid,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if active_company_id == other_company_id {
            return Err(DomainError::Invalid {
                field: "company_id",
                message: SELF_LINK.to_string(),
            });
        }
        let (low_company_id, high_company_id) = pair(active_company_id, other_company_id);
        Ok(Self {
            data: SharingLinkData {
                id: Uuid::now_v7(),
                low_company_id,
                high_company_id,
                created_by,
                created_at,
                removal: None,
            },
        })
    }

    pub fn restore(data: SharingLinkData) -> Self {
        Self { data }
    }

    pub fn id(&self) -> Uuid {
        self.data.id
    }

    pub fn low_company_id(&self) -> Uuid {
        self.data.low_company_id
    }

    pub fn high_company_id(&self) -> Uuid {
        self.data.high_company_id
    }

    pub fn created_by(&self) -> Uuid {
        self.data.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.data.created_at
    }

    pub fn removal(&self) -> Option<LinkRemoval> {
        self.data.removal
    }

    pub fn is_removed(&self) -> bool {
        self.data.removal.is_some()
    }

    pub fn other_side(&self, company_id: Uuid) -> Option<Uuid> {
        if company_id == self.data.low_company_id {
            Some(self.data.high_company_id)
        } else if company_id == self.data.high_company_id {
            Some(self.data.low_company_id)
        } else {
            None
        }
    }

    pub fn remove(&mut self, removed_by: Uuid, removed_at: DateTime<Utc>) {
        if self.data.removal.is_none() {
            self.data.removal = Some(LinkRemoval {
                removed_by,
                removed_at,
            });
        }
    }
}

pub fn pair(one: Uuid, other: Uuid) -> (Uuid, Uuid) {
    if one < other {
        (one, other)
    } else {
        (other, one)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pair_is_stored_in_uuid_order_whichever_side_creates_it() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let from_a = SharingLink::new(a, b, Uuid::now_v7(), Utc::now()).unwrap();
        let from_b = SharingLink::new(b, a, Uuid::now_v7(), Utc::now()).unwrap();

        assert_eq!(
            (from_a.low_company_id(), from_a.high_company_id()),
            (from_b.low_company_id(), from_b.high_company_id())
        );
        assert!(from_a.low_company_id() < from_a.high_company_id());
    }

    #[test]
    fn a_company_is_never_linked_to_itself() {
        let company = Uuid::now_v7();

        let error = SharingLink::new(company, company, Uuid::now_v7(), Utc::now()).unwrap_err();

        assert!(matches!(
            error,
            DomainError::Invalid { field: "company_id", message } if message == SELF_LINK
        ));
    }

    #[test]
    fn each_side_sees_the_other_and_a_third_company_sees_none() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let link = SharingLink::new(a, b, Uuid::now_v7(), Utc::now()).unwrap();

        assert_eq!(link.other_side(a), Some(b));
        assert_eq!(link.other_side(b), Some(a));
        assert_eq!(link.other_side(Uuid::now_v7()), None);
    }

    #[test]
    fn removing_keeps_the_first_removal() {
        let mut link =
            SharingLink::new(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7(), Utc::now()).unwrap();
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());

        link.remove(first, Utc::now());
        link.remove(second, Utc::now());

        assert!(link.is_removed());
        assert_eq!(
            link.removal().map(|removal| removal.removed_by),
            Some(first)
        );
    }
}
