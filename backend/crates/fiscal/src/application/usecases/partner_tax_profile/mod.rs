pub mod get;
pub mod list;
pub mod update;

use std::collections::HashMap;

use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

use crate::application::ports::partner_directory::{
    PartnerDirectory, PartnerDocument, PartnerInfo,
};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::usecases::unique;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;
use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;
use crate::enterprise::value_objects::state_registration::StateRegistration;
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSource {
    Set,
    Derived,
}

impl ProfileSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProfileSource::Set => "set",
            ProfileSource::Derived => "derived",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerProfile {
    pub partner_id: Uuid,
    pub partner: Option<PartnerInfo>,
    pub profile: Option<CustomerTaxProfile>,
    pub source: ProfileSource,
    pub derived: Option<CustomerTaxProfile>,
}

/// `None` without a document or a readable state registration: the kind of
/// person (PF/PJ) comes from the document, so nothing is derived without one.
pub fn derived_key(partner: &PartnerInfo) -> Option<SystemTaxProfile> {
    key_of(
        partner.document.as_ref()?,
        partner.state_registration.as_deref(),
    )
}

fn key_of(document: &Document, registration: Option<&str>) -> Option<SystemTaxProfile> {
    let registration = StateRegistration::read(registration).ok()?;
    Some(SystemTaxProfile::derive(
        document.kind(),
        registration.as_ref(),
    ))
}

/// The one profile that every document in use of a partner with several derives, when it is one.
fn shared_key(partner: &PartnerInfo, documents: &[PartnerDocument]) -> Option<SystemTaxProfile> {
    let mut keys = documents
        .iter()
        .filter(|document| document.partner_id == partner.id && !document.removed)
        .map(|document| key_of(&document.document, document.state_registration.as_deref()));
    let first = keys.next()??;
    keys.all(|key| key == Some(first)).then_some(first)
}

pub async fn partners(
    directory: &dyn PartnerDirectory,
    company_id: Uuid,
    ids: Vec<Uuid>,
) -> Result<HashMap<Uuid, PartnerInfo>, UseCaseError> {
    let ids = unique(ids);
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(directory
        .details(company_id, &ids)
        .await?
        .into_iter()
        .map(|partner| (partner.id, partner))
        .collect())
}

pub async fn resolve(
    tax_profiles: &dyn CustomerTaxProfileRepository,
    directory: &dyn PartnerDirectory,
    company_id: Uuid,
    entries: Vec<(Uuid, Option<PartnerInfo>, Option<PartnerTaxProfile>)>,
) -> Result<Vec<PartnerProfile>, UseCaseError> {
    let set_ids: Vec<Uuid> = entries
        .iter()
        .filter_map(|(_, _, set)| set.map(|set| set.profile_id()))
        .collect();
    let set_profiles: HashMap<Uuid, CustomerTaxProfile> = if set_ids.is_empty() {
        HashMap::new()
    } else {
        tax_profiles
            .find_many(company_id, &unique(set_ids))
            .await?
            .into_iter()
            .map(|profile| (profile.id(), profile))
            .collect()
    };
    let without_one: Vec<Uuid> = entries
        .iter()
        .filter_map(|(_, partner, _)| partner.as_ref())
        .filter(|partner| partner.document.is_none())
        .map(|partner| partner.id)
        .collect();
    let documents = if without_one.is_empty() {
        Vec::new()
    } else {
        directory.documents(company_id, &without_one).await?
    };
    let mut system: HashMap<SystemTaxProfile, Option<CustomerTaxProfile>> = HashMap::new();

    let mut resolved = Vec::with_capacity(entries.len());
    for (partner_id, partner, set) in entries {
        let key = partner
            .as_ref()
            .and_then(|partner| derived_key(partner).or_else(|| shared_key(partner, &documents)));
        let derived = match key {
            Some(key) => match system.get(&key) {
                Some(found) => found.clone(),
                None => {
                    let found = tax_profiles.system(company_id, key).await?;
                    system.insert(key, found.clone());
                    found
                }
            },
            None => None,
        };
        let (profile, source) = match set {
            Some(set) => (
                set_profiles.get(&set.profile_id()).cloned(),
                ProfileSource::Set,
            ),
            None => (derived.clone(), ProfileSource::Derived),
        };
        resolved.push(PartnerProfile {
            partner_id,
            partner,
            profile,
            source,
            derived,
        });
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{BUYER_CNPJ, FARMER_CPF, partner};

    #[test]
    fn derives_the_system_profile_from_the_document_and_the_registration() {
        let id = Uuid::now_v7();

        assert_eq!(
            derived_key(&partner(id, "João", FARMER_CPF, Some("9012345678"), "PR")),
            Some(SystemTaxProfile::RuralProducer)
        );
        assert_eq!(
            derived_key(&partner(
                id,
                "Trading",
                BUYER_CNPJ,
                Some("1234567890"),
                "PR"
            )),
            Some(SystemTaxProfile::Taxpayer)
        );
        assert_eq!(
            derived_key(&partner(id, "Trading", BUYER_CNPJ, Some("ISENTO"), "PR")),
            Some(SystemTaxProfile::NonTaxpayer)
        );
        assert_eq!(
            derived_key(&partner(id, "João", FARMER_CPF, None, "PR")),
            Some(SystemTaxProfile::NonTaxpayer)
        );
        assert_eq!(
            derived_key(&partner(id, "João", FARMER_CPF, Some("P-0123"), "PR")),
            None
        );
    }

    #[test]
    fn a_partner_without_a_document_derives_no_profile() {
        let mut partner = partner(Uuid::now_v7(), "João", FARMER_CPF, Some("ISENTO"), "PR");
        partner.document = None;

        assert_eq!(derived_key(&partner), None);
    }
}
