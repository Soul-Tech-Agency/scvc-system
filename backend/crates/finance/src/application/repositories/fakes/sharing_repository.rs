use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::sharing_repository::{NamedOffer, SharingRepository};
use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::sharing_link::{SharingLink, pair};

impl FakeFinance {
    fn named(&self, offers: Vec<AccountOffer>) -> Vec<NamedOffer> {
        let state = self.state();
        let mut named: Vec<NamedOffer> = offers
            .into_iter()
            .filter_map(|offer| {
                state
                    .accounts
                    .iter()
                    .find(|account| {
                        account.id() == offer.account_id()
                            && account.company_id() == offer.account_company_id()
                            && !account.is_removed()
                    })
                    .map(|account| NamedOffer {
                        offer,
                        account_name: account.name().to_string(),
                    })
            })
            .collect();
        named.sort_by(|a, b| {
            (a.account_name.as_str(), a.offer.id()).cmp(&(b.account_name.as_str(), b.offer.id()))
        });
        named
    }

    fn live_link(&self, id: Uuid) -> bool {
        self.state()
            .sharing_links
            .iter()
            .any(|link| link.id() == id && !link.is_removed())
    }
}

#[async_trait]
impl SharingRepository for FakeFinance {
    async fn find_link(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<SharingLink>, RepositoryError> {
        Ok(self
            .state()
            .sharing_links
            .iter()
            .find(|link| {
                link.id() == id && link.other_side(company_id).is_some() && !link.is_removed()
            })
            .copied())
    }

    async fn live_link_between(&self, one: Uuid, other: Uuid) -> Result<bool, RepositoryError> {
        let (low, high) = pair(one, other);
        Ok(self.state().sharing_links.iter().any(|link| {
            link.low_company_id() == low && link.high_company_id() == high && !link.is_removed()
        }))
    }

    async fn links(&self, company_id: Uuid) -> Result<Vec<SharingLink>, RepositoryError> {
        let mut links: Vec<SharingLink> = self
            .state()
            .sharing_links
            .iter()
            .filter(|link| link.other_side(company_id).is_some() && !link.is_removed())
            .copied()
            .collect();
        links.sort_by_key(|link| std::cmp::Reverse((link.created_at(), link.id())));
        Ok(links)
    }

    async fn offers_on(
        &self,
        company_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Vec<NamedOffer>, RepositoryError> {
        let offers: Vec<AccountOffer> = self
            .state()
            .account_offers
            .iter()
            .filter(|offer| {
                link_ids.contains(&offer.link_id())
                    && !offer.is_withdrawn()
                    && (offer.account_company_id() == company_id
                        || offer.offered_to_company_id() == company_id)
            })
            .copied()
            .collect();
        Ok(self.named(offers))
    }

    async fn offers_to(&self, company_id: Uuid) -> Result<Vec<NamedOffer>, RepositoryError> {
        let offers: Vec<AccountOffer> = self
            .state()
            .account_offers
            .iter()
            .filter(|offer| offer.offered_to_company_id() == company_id && !offer.is_withdrawn())
            .copied()
            .collect();
        let live: Vec<AccountOffer> = offers
            .into_iter()
            .filter(|offer| self.live_link(offer.link_id()))
            .collect();
        Ok(self.named(live))
    }

    async fn live_offer(
        &self,
        account_company_id: Uuid,
        link_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<AccountOffer>, RepositoryError> {
        Ok(self
            .state()
            .account_offers
            .iter()
            .find(|offer| {
                offer.account_company_id() == account_company_id
                    && offer.link_id() == link_id
                    && offer.account_id() == account_id
                    && !offer.is_withdrawn()
            })
            .copied())
    }

    async fn live_offers_of_link(
        &self,
        link_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError> {
        Ok(self
            .state()
            .account_offers
            .iter()
            .filter(|offer| offer.link_id() == link_id && !offer.is_withdrawn())
            .copied()
            .collect())
    }
}
