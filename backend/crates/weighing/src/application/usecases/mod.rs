pub mod company_data;
pub mod discount_alias;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod open_ticket;
pub mod participant_alias;
pub mod product_alias;
pub mod scale;
pub mod scale_program;
pub mod ticket;

use std::collections::HashMap;

use shared_kernel::{Actor, Caller, CallerKind, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::product_catalog::CatalogProduct;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::ticket::decide_manual::APPROVE_MANUAL_PERMISSION;

use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::text::SEARCH;

fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}

fn rule(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code,
        message: message.to_string(),
    })
}

fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    require_system_caller(actor.caller())
}

fn require_system_caller(caller: &Caller) -> Result<(), UseCaseError> {
    match caller.kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

/// What the scale's program sends counts as the scale's and may move the stock with no approval,
/// so a person who sends it must be able to approve.
fn require_scale_sender(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("ticket:create")?;
    if actor.user_id().is_some() {
        actor.require(APPROVE_MANUAL_PERMISSION)?;
    }
    Ok(())
}

fn unique(ids: impl IntoIterator<Item = Uuid>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = ids.into_iter().collect();
    ids.sort();
    ids.dedup();
    ids
}

fn name_search(text: Option<&str>) -> Result<Option<NormalizedName>, DomainError> {
    Ok(SEARCH
        .optional(text)?
        .map(|text| NormalizedName::new(&text))
        .filter(|name| !name.is_empty()))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AliasLabels {
    scales: HashMap<Uuid, String>,
    links: HashMap<Uuid, String>,
    products: HashMap<Uuid, CatalogProduct>,
}

impl AliasLabels {
    async fn load(
        scales: &dyn ScaleRepository,
        company_id: Uuid,
        scale_ids: Vec<Uuid>,
        links: HashMap<Uuid, String>,
    ) -> Result<Self, UseCaseError> {
        let scale_ids = unique(scale_ids);
        let scales = if scale_ids.is_empty() {
            HashMap::new()
        } else {
            scales
                .find_many(company_id, &scale_ids)
                .await?
                .into_iter()
                .map(|scale| (scale.id(), scale.name().to_string()))
                .collect()
        };
        Ok(Self {
            scales,
            links,
            products: HashMap::new(),
        })
    }

    fn with_products(self, products: HashMap<Uuid, CatalogProduct>) -> Self {
        Self { products, ..self }
    }

    pub fn scale_name(&self, scale_id: Uuid) -> Option<&str> {
        self.scales.get(&scale_id).map(String::as_str)
    }

    pub fn link_name(&self, id: Uuid) -> Option<&str> {
        self.links.get(&id).map(String::as_str)
    }

    pub fn product(&self, id: Uuid) -> Option<&CatalogProduct> {
        self.products.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_search_is_normalized_and_an_empty_one_is_no_filter() {
        assert_eq!(
            name_search(Some(" Magno ANTÔNIO "))
                .unwrap()
                .unwrap()
                .as_str(),
            "magno antonio"
        );
        assert_eq!(name_search(Some("%%")).unwrap(), None);
        assert!(name_search(Some("a\u{0}b")).is_err());
    }

    #[test]
    fn only_the_system_passes_require_system() {
        let company_id = Uuid::now_v7();

        assert!(require_system(&Actor::system(None, company_id)).is_ok());
        assert!(matches!(
            require_system(&fixtures::owner(company_id)),
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
