pub mod get;
pub mod remove;
pub mod set;

use serde_json::{Value, json};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::company_logo::CompanyLogo;

/// The logo is for the members, on the system's screens: never a key nor the assistant.
fn require_member(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden("assistant"));
    }
    Ok(user_id)
}

fn require_change(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = require_member(actor)?;
    actor.require("company:update")?;
    Ok(user_id)
}

fn logo_json(logo: &CompanyLogo) -> Value {
    json!({
        "sha256": hex::encode(&logo.sha256),
        "media_type": logo.format.mime(),
        "width_px": logo.width_px,
        "height_px": logo.height_px,
    })
}

/// Deletes the files of a logo no row points to. One that stays goes with the company's purge.
async fn delete_files(file_storage: &dyn FileStorage, logo: &CompanyLogo) {
    for key in logo.keys() {
        if let Err(error) = file_storage.delete(&key).await {
            tracing::error!(
                company_id = %logo.company_id,
                file_id = %logo.file_id,
                error = %error,
                "a file that is no longer the company's logo is still stored"
            );
        }
    }
}

#[cfg(test)]
mod testing {
    use std::collections::BTreeSet;

    use shared_kernel::AssistantReach;

    use super::*;
    use crate::application::usecases::fixtures::{owner_of, restricted_in};
    use crate::enterprise::entities::company::Company;

    pub fn owner(company: &Company) -> Actor {
        owner_of(company, Uuid::now_v7())
    }

    pub fn editor(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["company:update"])
    }

    pub fn member(company: &Company) -> Actor {
        restricted_in(company, Uuid::now_v7(), &["partner:read", "member:update"])
    }

    pub fn assistant(company: &Company) -> Actor {
        Actor::assistant(
            None,
            Uuid::now_v7(),
            company.id(),
            true,
            BTreeSet::new(),
            AssistantReach::Member,
            Uuid::now_v7(),
        )
    }

    pub fn key(company: &Company) -> Actor {
        Actor::integration(
            None,
            Uuid::now_v7(),
            company.id(),
            ["company:update".to_string()].into_iter().collect(),
        )
    }

    pub fn is_forbidden<T>(result: Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(_)))
    }
}
