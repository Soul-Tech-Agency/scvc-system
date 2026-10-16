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

const PERSONAL_FIELDS: [&str; 9] = [
    "/name",
    "/phone",
    "/document",
    "/state_registration",
    "/address/street",
    "/address/number",
    "/address/complement",
    "/address/district",
    "/address/zip",
];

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
        let mut fields = address_fields();
        fields.complement = Some("Sala 2".to_string());
        let mut partner = full_partner();
        partner.change_address(Some(Address::new(fields).unwrap()));
        let json = partner_json(&partner);

        for pointer in PERSONAL_FIELDS {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
    }

    #[test]
    fn the_state_registration_and_the_address_are_personal_but_not_the_city_and_the_state() {
        assert_eq!(
            PERSONAL_FIELDS,
            [
                "/name",
                "/phone",
                "/document",
                "/state_registration",
                "/address/street",
                "/address/number",
                "/address/complement",
                "/address/district",
                "/address/zip",
            ]
        );
    }

    fn partner_with_a_complement() -> Partner {
        let mut fields = address_fields();
        fields.complement = Some("Sala 2".to_string());
        let mut partner = full_partner();
        partner.change_address(Some(Address::new(fields).unwrap()));
        partner
    }

    fn leaves(value: &serde_json::Value, path: String, found: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, child) in map {
                    leaves(child, format!("{path}/{key}"), found);
                }
            }
            serde_json::Value::Array(items) => {
                for (index, child) in items.iter().enumerate() {
                    leaves(child, format!("{path}/{index}"), found);
                }
            }
            _ => found.push(path),
        }
    }

    #[test]
    fn every_audited_value_is_personal_or_an_id_a_type_a_date_the_city_or_the_state() {
        let json = partner_json(&partner_with_a_complement());
        let mut found = Vec::new();
        leaves(&json, String::new(), &mut found);

        let mut unmarked: Vec<String> = found
            .into_iter()
            .filter(|path| !PERSONAL_FIELDS.contains(&path.as_str()))
            .collect();
        unmarked.sort();

        assert_eq!(
            unmarked,
            [
                "/address/city",
                "/address/city_code",
                "/address/state",
                "/company_id",
                "/created_at",
                "/deleted_at",
                "/id",
                "/types/0",
                "/types/1",
            ]
        );
    }

    #[test]
    fn anonymizing_the_personal_fields_leaves_no_identifying_text_and_keeps_the_city_and_the_state()
    {
        let mut json = partner_json(&partner_with_a_complement());

        for pointer in PERSONAL_FIELDS {
            *json.pointer_mut(pointer).unwrap() = serde_json::json!("[anonymized]");
        }

        let text = json.to_string();
        for identifying in [
            "João",
            "5514999999999",
            "52998224725",
            "ISENTO",
            "Rua das Flores",
            "Sala 2",
            "Centro",
            "17010000",
        ] {
            assert!(!text.contains(identifying), "{identifying}");
        }
        assert_eq!(json["address"]["number"], "[anonymized]");
        assert_eq!(json["address"]["city"], "Bauru");
        assert_eq!(json["address"]["city_code"], "3506003");
        assert_eq!(json["address"]["state"], "SP");
    }

    #[test]
    fn a_partner_without_an_address_has_no_address_path_to_anonymize() {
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

        for pointer in PERSONAL_FIELDS
            .iter()
            .filter(|pointer| pointer.starts_with("/address/"))
        {
            assert!(json.pointer(pointer).is_none(), "{pointer}");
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
