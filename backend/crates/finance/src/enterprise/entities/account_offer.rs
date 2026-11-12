use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::sharing_link::SharingLink;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfferWithdrawal {
    pub withdrawn_by: Uuid,
    pub withdrawn_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountOfferData {
    pub id: Uuid,
    pub link_id: Uuid,
    pub account_id: Uuid,
    pub account_company_id: Uuid,
    pub offered_to_company_id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub withdrawal: Option<OfferWithdrawal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountOffer {
    data: AccountOfferData,
}

impl AccountOffer {
    pub fn new(
        link: &SharingLink,
        account_company_id: Uuid,
        account_id: Uuid,
        created_by: Uuid,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let offered_to_company_id = link
            .other_side(account_company_id)
            .filter(|_| !link.is_removed())
            .ok_or(DomainError::Invalid {
                field: "link_id",
                message: "Este vínculo não é desta companhia.".to_string(),
            })?;
        Ok(Self {
            data: AccountOfferData {
                id: Uuid::now_v7(),
                link_id: link.id(),
                account_id,
                account_company_id,
                offered_to_company_id,
                created_by,
                created_at,
                withdrawal: None,
            },
        })
    }

    pub fn restore(data: AccountOfferData) -> Self {
        Self { data }
    }

    pub fn id(&self) -> Uuid {
        self.data.id
    }

    pub fn link_id(&self) -> Uuid {
        self.data.link_id
    }

    pub fn account_id(&self) -> Uuid {
        self.data.account_id
    }

    pub fn account_company_id(&self) -> Uuid {
        self.data.account_company_id
    }

    pub fn offered_to_company_id(&self) -> Uuid {
        self.data.offered_to_company_id
    }

    pub fn created_by(&self) -> Uuid {
        self.data.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.data.created_at
    }

    pub fn withdrawal(&self) -> Option<OfferWithdrawal> {
        self.data.withdrawal
    }

    pub fn is_withdrawn(&self) -> bool {
        self.data.withdrawal.is_some()
    }

    pub fn withdraw(&mut self, withdrawn_by: Uuid, withdrawn_at: DateTime<Utc>) {
        if !self.is_withdrawn() {
            self.data.withdrawal = Some(OfferWithdrawal {
                withdrawn_by,
                withdrawn_at,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_is_the_links_other_side_never_an_input() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let link = SharingLink::new(b, a, Uuid::now_v7(), Utc::now()).unwrap();

        let offer =
            AccountOffer::new(&link, a, Uuid::now_v7(), Uuid::now_v7(), Utc::now()).unwrap();

        assert_eq!(offer.account_company_id(), a);
        assert_eq!(offer.offered_to_company_id(), b);
        assert_eq!(offer.link_id(), link.id());
        assert!(!offer.is_withdrawn());
    }

    #[test]
    fn a_company_outside_the_link_or_a_removed_link_offers_nothing() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let mut link = SharingLink::new(a, b, Uuid::now_v7(), Utc::now()).unwrap();

        assert!(
            AccountOffer::new(
                &link,
                Uuid::now_v7(),
                Uuid::now_v7(),
                Uuid::now_v7(),
                Utc::now()
            )
            .is_err()
        );
        link.remove(Uuid::now_v7(), Utc::now());
        assert!(AccountOffer::new(&link, a, Uuid::now_v7(), Uuid::now_v7(), Utc::now()).is_err());
    }

    #[test]
    fn withdrawing_keeps_the_first_withdrawal() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let link = SharingLink::new(a, b, Uuid::now_v7(), Utc::now()).unwrap();
        let mut offer =
            AccountOffer::new(&link, a, Uuid::now_v7(), Uuid::now_v7(), Utc::now()).unwrap();
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());

        offer.withdraw(first, Utc::now());
        offer.withdraw(second, Utc::now());

        assert_eq!(
            offer.withdrawal().map(|withdrawal| withdrawal.withdrawn_by),
            Some(first)
        );
    }
}
