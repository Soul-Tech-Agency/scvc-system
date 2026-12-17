pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, AddressFields, Document, PartnerType, Phone};

use crate::enterprise::entities::partner::Partner;
use crate::enterprise::value_objects::partner::phones::{
    MAX_PHONES, PartnerPhone, PartnerPhones, PhoneLabel,
};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

const PERSONAL_FIELDS: [&str; 10] = [
    "/name",
    "/phone",
    "/phones",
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
        "phone": partner.phone().map(Phone::as_str),
        "phones": partner.phones().as_slice().iter().map(|phone| json!({
            "phone": phone.phone().as_str(),
            "label": phone.label().map(PhoneLabel::as_str),
            "is_main": phone.is_main(),
        })).collect::<Vec<_>>(),
        "document": partner.document().map(Document::as_str),
        "person_kind": partner.person_kind().as_str(),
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

pub struct PartnerPhoneInput {
    pub phone: String,
    pub label: Option<Option<String>>,
    pub is_main: bool,
}

fn phone_list(
    input: &[PartnerPhoneInput],
    stored: Option<&PartnerPhones>,
) -> Result<PartnerPhones, DomainError> {
    if input.len() > MAX_PHONES {
        return Err(DomainError::Invalid {
            field: "phones",
            message: "Um parceiro pode ter até 5 telefones.".to_string(),
        });
    }
    let phones = input
        .iter()
        .map(|item| {
            let phone = Phone::new(&item.phone).map_err(|error| match error {
                DomainError::Invalid { message, .. } => DomainError::Invalid {
                    field: "phones",
                    message,
                },
                other => other,
            })?;
            let label = match &item.label {
                Some(label) => label.as_deref().map(PhoneLabel::new).transpose()?.flatten(),
                None => stored
                    .into_iter()
                    .flat_map(PartnerPhones::as_slice)
                    .find(|kept| kept.phone() == &phone)
                    .and_then(|kept| kept.label().cloned()),
            };
            Ok(PartnerPhone::new(phone, label, item.is_main))
        })
        .collect::<Result<Vec<_>, DomainError>>()?;
    PartnerPhones::new(phones)
}

fn phones(
    phone: Option<&str>,
    list: Option<&[PartnerPhoneInput]>,
    stored: Option<&PartnerPhones>,
) -> Result<Option<PartnerPhones>, DomainError> {
    let Some(list) = list else {
        return Ok(None);
    };
    let phones = phone_list(list, stored)?;
    if let Some(phone) = phone.filter(|phone| !phone.trim().is_empty())
        && Some(&Phone::new(phone)?) != phones.main().map(PartnerPhone::phone)
    {
        return Err(DomainError::Invalid {
            field: "phone",
            message: "O telefone deve ser o principal da lista.".to_string(),
        });
    }
    Ok(Some(phones))
}

pub(crate) fn document(input: Option<&str>) -> Result<Option<Document>, DomainError> {
    input
        .filter(|value| !value.trim().is_empty())
        .map(Document::new)
        .transpose()
}

pub(crate) fn state_registration(
    input: Option<&str>,
) -> Result<Option<StateRegistration>, DomainError> {
    input
        .filter(|value| !value.trim().is_empty())
        .map(StateRegistration::new)
        .transpose()
}

pub(crate) fn address(input: Option<AddressFields>) -> Result<Option<Address>, DomainError> {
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
            PartnerPhones::single(Phone::new("+5514999999999").unwrap()),
            Some(Document::new("52998224725").unwrap()),
            None,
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
                json.pointer(pointer)
                    .is_some_and(|value| value.is_string() || value.is_array()),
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
                "/phones",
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
            .filter(|path| {
                !PERSONAL_FIELDS
                    .iter()
                    .any(|field| path == field || path.starts_with(&format!("{field}/")))
            })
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
                "/person_kind",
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
    fn anonymizing_hides_every_phone_and_its_label() {
        let mut partner = full_partner();
        partner.change_phones(
            phone_list(
                &[
                    PartnerPhoneInput {
                        phone: "(14) 3222-1111".to_string(),
                        label: Some(Some("Fazenda do João".to_string())),
                        is_main: false,
                    },
                    PartnerPhoneInput {
                        phone: "(14) 98888-7777".to_string(),
                        label: None,
                        is_main: true,
                    },
                ],
                None,
            )
            .unwrap(),
        );
        let mut json = partner_json(&partner);
        assert_eq!(
            json["phones"],
            serde_json::json!([
                { "phone": "+5514988887777", "label": null, "is_main": true },
                { "phone": "+551432221111", "label": "Fazenda do João", "is_main": false },
            ])
        );

        for pointer in PERSONAL_FIELDS {
            *json.pointer_mut(pointer).unwrap() = serde_json::json!("[anonymized]");
        }

        let text = json.to_string();
        for identifying in ["5514988887777", "551432221111", "Fazenda"] {
            assert!(!text.contains(identifying), "{identifying}");
        }
    }

    #[test]
    fn a_phone_list_reports_its_errors_on_phones() {
        let item = |phone: &str, label: Option<&str>, is_main: bool| PartnerPhoneInput {
            phone: phone.to_string(),
            label: label.map(|label| Some(label.to_string())),
            is_main,
        };

        let mut six_invalid: Vec<PartnerPhoneInput> =
            (0..6).map(|_| item("abc", None, true)).collect();
        match phone_list(&six_invalid, None) {
            Err(DomainError::Invalid { message, .. }) => {
                assert_eq!(message, "Um parceiro pode ter até 5 telefones.")
            }
            other => panic!("{other:?}"),
        }
        six_invalid.truncate(1);
        for list in [
            six_invalid,
            vec![item("abc", None, true)],
            vec![item("14988887777", Some(&"a".repeat(31)), true)],
            vec![item("14988887777", None, false)],
        ] {
            assert!(matches!(
                phone_list(&list, None),
                Err(DomainError::Invalid {
                    field: "phones",
                    ..
                })
            ));
        }
        let listed = phone_list(&[item("14988887777", Some("  "), true)], None).unwrap();
        assert_eq!(listed.main().unwrap().label(), None);
    }

    #[test]
    fn phone_and_phones_together_must_agree_on_the_main() {
        let list = [
            PartnerPhoneInput {
                phone: "14988887777".to_string(),
                label: None,
                is_main: true,
            },
            PartnerPhoneInput {
                phone: "1432221111".to_string(),
                label: None,
                is_main: false,
            },
        ];

        assert_eq!(phones(Some("x"), None, None).unwrap(), None);
        assert!(
            phones(Some("(14) 98888-7777"), Some(&list), None)
                .unwrap()
                .is_some()
        );
        assert!(matches!(
            phones(Some("(14) 3222-1111"), Some(&list), None),
            Err(DomainError::Invalid { field: "phone", .. })
        ));
    }

    #[test]
    fn a_partner_without_an_address_has_no_address_path_to_anonymize() {
        let partner = Partner::new(
            Uuid::now_v7(),
            "João",
            PartnerPhones::single(Phone::new("+5514999999999").unwrap()),
            Some(Document::new("52998224725").unwrap()),
            None,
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
            PartnerPhones::single(Phone::new("+5514999999999").unwrap()),
            Some(Document::new("52998224725").unwrap()),
            None,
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
    fn a_blank_document_is_none_and_an_invalid_one_is_refused_on_document() {
        assert_eq!(document(None).unwrap(), None);
        assert_eq!(document(Some("")).unwrap(), None);
        assert_eq!(document(Some(" \t ")).unwrap(), None);
        assert_eq!(
            document(Some("529.982.247-25")).unwrap().unwrap().as_str(),
            "52998224725"
        );
        assert!(matches!(
            document(Some("529.982.247-24")),
            Err(DomainError::Invalid {
                field: "document",
                ..
            })
        ));
    }

    #[test]
    fn a_partner_without_a_document_audits_a_null_document_that_anonymizes() {
        use crate::enterprise::value_objects::partner::person_kind::PersonKind;

        let partner = Partner::new(
            Uuid::now_v7(),
            "João",
            PartnerPhones::empty(),
            None,
            Some(PersonKind::Individual),
            vec![PartnerType::Customer],
            None,
            None,
        )
        .unwrap();
        let mut json = partner_json(&partner);

        assert!(json.pointer("/document").unwrap().is_null());
        assert_eq!(json["person_kind"], "individual");
        for pointer in PERSONAL_FIELDS
            .iter()
            .filter(|pointer| !pointer.starts_with("/address/"))
        {
            *json.pointer_mut(pointer).unwrap() = serde_json::json!("[anonymized]");
        }
        assert_eq!(json["document"], "[anonymized]");
        assert!(!json.to_string().contains("João"));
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
