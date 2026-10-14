pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, AddressFields, PartnerType};

use crate::enterprise::entities::partner::Partner;
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

const PERSONAL_FIELDS: [&str; 3] = ["/name", "/phone", "/document"];

fn partner_json(partner: &Partner) -> serde_json::Value {
    json!({
        "id": partner.id(),
        "company_id": partner.company_id(),
        "name": partner.name(),
        "phone": partner.phone().as_str(),
        "document": partner.document().as_str(),
        "types": partner.types().iter().map(PartnerType::as_str).collect::<Vec<_>>(),
        "state_registration": partner.state_registration().map(StateRegistration::as_str),
        "address": partner.address().map(|address| json!({
            "street": address.street(),
            "number": address.number(),
            "complement": address.complement(),
            "district": address.district(),
            "city": address.city(),
            "city_code": address.city_code(),
            "state": address.state(),
            "zip": address.zip(),
        })),
        "created_at": partner.created_at(),
        "deleted_at": partner.deleted_at(),
    })
}

fn state_registration(input: Option<&str>) -> Result<Option<StateRegistration>, DomainError> {
    input
        .filter(|value| !value.trim().is_empty())
        .map(StateRegistration::new)
        .transpose()
}

fn address(input: Option<AddressFields>) -> Result<Option<Address>, DomainError> {
    input.map(Address::new).transpose()
}

#[cfg(test)]
fn address_fields() -> AddressFields {
    AddressFields {
        street: "Rua das Flores".to_string(),
        number: "100".to_string(),
        complement: None,
        district: "Centro".to_string(),
        city: "Bauru".to_string(),
        city_code: "3506003".to_string(),
        state: "SP".to_string(),
        zip: "17010-000".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::{Address, Document, Phone};
    use uuid::Uuid;

    use super::*;

    fn full_partner() -> Partner {
        Partner::new(
            Uuid::now_v7(),
            "João",
            Phone::new("+5514999999999").unwrap(),
            Document::new("52998224725").unwrap(),
            vec![PartnerType::Producer, PartnerType::Driver],
            Some(StateRegistration::new("ISENTO").unwrap()),
            Some(Address::new(address_fields()).unwrap()),
        )
        .unwrap()
    }

    #[test]
    fn every_personal_field_points_to_a_value_of_the_audited_partner() {
        let json = partner_json(&full_partner());

        for pointer in PERSONAL_FIELDS {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
    }

    #[test]
    fn the_audited_partner_lists_its_types_in_order_and_its_address_as_a_group() {
        let json = partner_json(&full_partner());

        assert_eq!(json["types"], serde_json::json!(["producer", "driver"]));
        assert_eq!(json["state_registration"], "ISENTO");
        assert_eq!(json["address"]["city_code"], "3506003");
        assert_eq!(json["address"]["zip"], "17010000");
        assert!(json["address"]["complement"].is_null());
    }

    #[test]
    fn a_partner_without_state_registration_and_address_audits_nulls() {
        let partner = Partner::new(
            Uuid::now_v7(),
            "João",
            Phone::new("+5514999999999").unwrap(),
            Document::new("52998224725").unwrap(),
            vec![PartnerType::Customer],
            None,
            None,
        )
        .unwrap();

        let json = partner_json(&partner);

        assert!(json["state_registration"].is_null());
        assert!(json["address"].is_null());
    }

    #[test]
    fn a_blank_state_registration_is_none() {
        assert_eq!(state_registration(None).unwrap(), None);
        assert_eq!(state_registration(Some("   ")).unwrap(), None);
        assert_eq!(state_registration(Some("")).unwrap(), None);
        assert!(state_registration(Some("12A")).is_err());
    }

    #[test]
    fn a_missing_address_is_none_and_an_invalid_one_is_refused() {
        assert_eq!(address(None).unwrap(), None);
        let mut fields = address_fields();
        fields.zip = "123".to_string();
        assert!(address(Some(fields)).is_err());
    }
}
