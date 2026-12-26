use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{SHARED_ACCOUNT_USE, Sharing};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedToCompany {
    pub account_id: Uuid,
    pub account_name: String,
    pub credit_card: bool,
    pub company_name: String,
}

pub struct ListOfferedAccountsUseCase {
    sharing: Sharing,
}

impl ListOfferedAccountsUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// An owner or `shared_account:use` (AC-29): the live offers to the active company on live
    /// links whose two companies still share an owner (D1.1), names only (Q4). Order: company
    /// name, account name.
    pub async fn handle(&self, actor: &Actor) -> Result<Vec<OfferedToCompany>, UseCaseError> {
        actor.require(SHARED_ACCOUNT_USE)?;
        let company_id = actor.company_id();
        let offers = self
            .sharing
            .repositories
            .sharing
            .offers_to(company_id)
            .await?;
        let mut others: Vec<Uuid> = offers
            .iter()
            .map(|offer| offer.offer.account_company_id())
            .collect();
        others.sort_unstable();
        others.dedup();
        let mut shared: HashMap<Uuid, bool> = HashMap::new();
        for other in &others {
            shared.insert(
                *other,
                self.sharing
                    .owners
                    .share_an_owner(company_id, *other)
                    .await?,
            );
        }
        let names = self.sharing.owners.company_names(&others).await?;
        let mut answer: Vec<OfferedToCompany> = offers
            .into_iter()
            .filter(|offer| {
                shared
                    .get(&offer.offer.account_company_id())
                    .copied()
                    .unwrap_or(false)
            })
            .map(|offer| OfferedToCompany {
                account_id: offer.offer.account_id(),
                account_name: offer.account_name,
                credit_card: offer.credit_card,
                company_name: names
                    .get(&offer.offer.account_company_id())
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect();
        answer.sort_by(|a, b| {
            (
                a.company_name.as_str(),
                a.account_name.as_str(),
                a.account_id,
            )
                .cmp(&(
                    b.company_name.as_str(),
                    b.account_name.as_str(),
                    b.account_id,
                ))
        });
        Ok(answer)
    }
}
