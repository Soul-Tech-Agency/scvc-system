//! Sharing links between two companies of the same owner and the accounts each offers to the
//! other (ADR 0025 S1-A: Decision 1, Delta 1 D1.1/D1.5, Delta 3a). Only names cross companies.
pub mod list_links;
pub mod list_offered;
pub mod register_link;
pub mod register_offer;
pub mod remove_link;
pub mod remove_offer;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::sharing_repository::{NamedOffer, OFFER_TARGET_GONE};
use crate::application::usecases::{Repositories, conflict, rule};
use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::sharing_link::SharingLink;

pub const SHARED_ACCOUNT_USE: &str = "shared_account:use";
pub const LINK_EXISTS: &str = "Estas companhias já estão vinculadas.";
pub const ALREADY_OFFERED: &str = "Esta conta já está oferecida a esta companhia.";
pub const OWNER_NOT_SHARED: &str = "As companhias não têm mais um dono em comum.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedAccountView {
    pub account_id: Uuid,
    pub account_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharingLinkView {
    pub id: Uuid,
    pub other_company_name: String,
    pub shared_owner: bool,
    pub created_at: DateTime<Utc>,
    pub offered_by_us: Vec<OfferedAccountView>,
    pub offered_to_us: Vec<OfferedAccountView>,
}

/// The use cases' collaborators: the module's repositories and the live ownership port.
#[derive(Clone)]
pub struct Sharing {
    pub repositories: Repositories,
    pub owners: Arc<dyn OwnerDirectory>,
    /// Whether another company's credit card can be used; `CREDIT_CARDS_OFFERED` out of the tests.
    pub credit_offered: bool,
}

fn owner_user(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    actor.require_owner()?;
    Ok(user_id)
}

fn link_exists() -> UseCaseError {
    conflict("company_link_exists", LINK_EXISTS)
}

fn already_offered() -> UseCaseError {
    conflict("account_already_offered", ALREADY_OFFERED)
}

fn owner_not_shared() -> UseCaseError {
    rule("link_owner_not_shared", OWNER_NOT_SHARED)
}

fn is_conflict(error: &RepositoryError, name: &str) -> bool {
    matches!(error, RepositoryError::Conflict(found) if found == name)
}

fn offer_error(error: RepositoryError) -> UseCaseError {
    if is_conflict(&error, "account_offers_live_uq") {
        already_offered()
    } else if is_conflict(&error, OFFER_TARGET_GONE) {
        UseCaseError::NotFound("account")
    } else {
        error.into()
    }
}

fn link_error(error: RepositoryError) -> UseCaseError {
    if is_conflict(&error, "sharing_links_live_uq") {
        link_exists()
    } else {
        error.into()
    }
}

pub(crate) async fn other_name(
    owners: &dyn OwnerDirectory,
    other_company_id: Uuid,
) -> Result<String, UseCaseError> {
    Ok(owners
        .company_names(&[other_company_id])
        .await?
        .remove(&other_company_id)
        .unwrap_or_default())
}

fn link_json(link: &SharingLink, other_company_name: &str) -> serde_json::Value {
    json!({
        "id": link.id(),
        "other_company_name": other_company_name,
        "created_by": link.created_by(),
        "created_at": link.created_at(),
        "removed_by": link.removal().map(|removal| removal.removed_by),
        "removed_at": link.removal().map(|removal| removal.removed_at),
    })
}

fn offer_json(
    offer: &AccountOffer,
    account_name: &str,
    other_company_name: &str,
    with_account_id: bool,
) -> serde_json::Value {
    let mut value = json!({
        "id": offer.id(),
        "link_id": offer.link_id(),
        "account_name": account_name,
        "other_company_name": other_company_name,
        "created_by": offer.created_by(),
        "created_at": offer.created_at(),
        "withdrawn_by": offer.withdrawal().map(|withdrawal| withdrawal.withdrawn_by),
        "withdrawn_at": offer.withdrawal().map(|withdrawal| withdrawal.withdrawn_at),
    });
    if with_account_id && let Some(fields) = value.as_object_mut() {
        fields.insert("account_id".to_string(), json!(offer.account_id()));
    }
    value
}

/// One copy per company (ADR 0025 Decision 7, the #61 precedent): the active company's first.
pub(crate) fn both_companies(
    actor: &Actor,
    other_company_id: Uuid,
    own: ActionPerformed,
    other: ActionPerformed,
) -> Vec<ActionPerformed> {
    let mut other = other;
    other.company_id = Some(other_company_id);
    let mut own = own;
    own.company_id = Some(actor.company_id());
    vec![own, other]
}

/// Withdraws a live offer of the active company, with the audit copy of each company.
pub(crate) async fn withdraw(
    owners: &dyn OwnerDirectory,
    actor: &Actor,
    user_id: Uuid,
    account_name: &str,
    before: AccountOffer,
) -> Result<(AccountOffer, Vec<ActionPerformed>), UseCaseError> {
    let mut offer = before;
    offer.withdraw(user_id, Utc::now());
    let other = offer.offered_to_company_id();
    let own_name = other_name(owners, actor.company_id()).await?;
    let other_name = other_name(owners, other).await?;
    let action = |name: &str, with_account_id: bool| {
        ActionPerformed::new(
            actor,
            "finance.account_offer.remove",
            "account_offer",
            offer.id(),
        )
        .before(offer_json(&before, account_name, name, with_account_id))
        .after(offer_json(&offer, account_name, name, with_account_id))
        .personal_fields(["/account_name"])
    };
    let actions = both_companies(
        actor,
        other,
        action(&other_name, true),
        action(&own_name, false),
    );
    Ok((offer, actions))
}

fn named(offer: &NamedOffer) -> OfferedAccountView {
    OfferedAccountView {
        account_id: offer.offer.account_id(),
        account_name: offer.account_name.clone(),
    }
}

async fn views(
    sharing: &Sharing,
    company_id: Uuid,
    links: Vec<SharingLink>,
) -> Result<Vec<SharingLinkView>, UseCaseError> {
    let ids: Vec<Uuid> = links.iter().map(SharingLink::id).collect();
    let others: Vec<Uuid> = links
        .iter()
        .filter_map(|link| link.other_side(company_id))
        .collect();
    let names: HashMap<Uuid, String> = sharing.owners.company_names(&others).await?;
    let offers = sharing
        .repositories
        .sharing
        .offers_on(company_id, &ids)
        .await?;
    let mut views = Vec::with_capacity(links.len());
    for link in links {
        let Some((other, other_company_name)) = link
            .other_side(company_id)
            .and_then(|other| names.get(&other).map(|name| (other, name.clone())))
        else {
            continue;
        };
        let on_link = offers
            .iter()
            .filter(|offer| offer.offer.link_id() == link.id());
        let (by_us, to_us): (Vec<&NamedOffer>, Vec<&NamedOffer>) =
            on_link.partition(|offer| offer.offer.account_company_id() == company_id);
        let shared_owner = sharing.owners.share_an_owner(company_id, other).await?;
        let offered_to_us = if shared_owner {
            to_us.into_iter().map(named).collect()
        } else {
            Vec::new()
        };
        views.push(SharingLinkView {
            id: link.id(),
            other_company_name,
            shared_owner,
            created_at: link.created_at(),
            offered_by_us: by_us.into_iter().map(named).collect(),
            offered_to_us,
        });
    }
    Ok(views)
}

async fn view_of(
    sharing: &Sharing,
    company_id: Uuid,
    link: SharingLink,
) -> Result<SharingLinkView, UseCaseError> {
    views(sharing, company_id, vec![link])
        .await?
        .pop()
        .ok_or(UseCaseError::NotFound("sharing_link"))
}
