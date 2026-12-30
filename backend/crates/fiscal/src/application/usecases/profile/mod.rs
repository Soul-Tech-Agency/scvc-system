pub mod get;
pub mod set_certificate;
pub mod set_environment;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Address, Document};
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::enterprise::entities::fiscal_profile::FiscalProfile;

pub const PERSONAL_FIELDS: [&str; 3] = ["/legal_name", "/trade_name", "/certificate/owner"];

pub fn address_json(address: &Address) -> Value {
    json!({
        "street": address.street(),
        "number": address.number(),
        "complement": address.complement(),
        "district": address.district(),
        "city": address.city(),
        "city_code": address.city_code(),
        "state": address.state(),
        "zip": address.zip(),
    })
}

pub fn profile_json(profile: &FiscalProfile) -> Value {
    json!({
        "company_id": profile.company_id(),
        "legal_name": profile.legal_name(),
        "trade_name": profile.trade_name(),
        "state_registration": profile.state_registration(),
        "tax_regime": profile.tax_regime().as_str(),
        "address": address_json(profile.address()),
        "environment": profile.environment().as_str(),
        "series": profile.series(),
        "next_number": profile.next_number(),
        "next_production_number": profile.next_production_number(),
        "payment_means": profile.payment_means().map(|means| means.as_str()),
        "certificate": profile.certificate().map(|certificate| json!({
            "owner": certificate.owner(),
            "expires_at": certificate.expires_at(),
        })),
    })
}

pub async fn company_document(
    companies: &dyn CompanyDirectory,
    company_id: Uuid,
) -> Result<Document, UseCaseError> {
    companies
        .documents(&[company_id])
        .await?
        .remove(&company_id)
        .ok_or(UseCaseError::NotFound("company"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::ready_profile;

    #[test]
    fn the_audited_profile_shows_only_the_certificates_owner_and_expiry() {
        let json = profile_json(&ready_profile(Uuid::now_v7()));

        assert_eq!(
            json["certificate"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["expires_at", "owner"]
        );
        assert!(!json.to_string().contains("sealed"));
        assert_eq!(json["address"]["state"], "PR");
    }
}
