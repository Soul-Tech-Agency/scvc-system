use std::collections::HashSet;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, Document, PartnerType, Phone};
use uuid::Uuid;

use super::required_name;
use crate::enterprise::value_objects::normalize_name;

const EXEMPT: &str = "ISENTO";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PartnerFields {
    pub(crate) name: String,
    pub(crate) phone: Phone,
    pub(crate) document: Document,
    pub(crate) types: Vec<PartnerType>,
    pub(crate) state_registration: Option<String>,
    pub(crate) address: Option<Address>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Partner {
    id: Uuid,
    company_id: Uuid,
    name: String,
    normalized_name: String,
    phone: Phone,
    document: Document,
    types: Vec<PartnerType>,
    state_registration: Option<String>,
    address: Option<Address>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Partner {
    pub(crate) fn new(company_id: Uuid, fields: PartnerFields) -> Result<Self, DomainError> {
        let mut partner = Self {
            id: Uuid::now_v7(),
            company_id,
            name: String::new(),
            normalized_name: String::new(),
            phone: fields.phone.clone(),
            document: fields.document.clone(),
            types: Vec::new(),
            state_registration: None,
            address: None,
            created_at: Utc::now(),
            deleted_at: None,
        };
        partner.update(fields)?;
        Ok(partner)
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        fields: PartnerFields,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        let mut partner = Self::new(company_id, fields)?;
        partner.id = id;
        partner.created_at = created_at;
        partner.deleted_at = deleted_at;
        Ok(partner)
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn normalized_name(&self) -> &str {
        &self.normalized_name
    }

    pub(crate) fn phone(&self) -> &Phone {
        &self.phone
    }

    pub(crate) fn document(&self) -> &Document {
        &self.document
    }

    pub(crate) fn types(&self) -> &[PartnerType] {
        &self.types
    }

    pub(crate) fn state_registration(&self) -> Option<&str> {
        self.state_registration.as_deref()
    }

    pub(crate) fn address(&self) -> Option<&Address> {
        self.address.as_ref()
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub(crate) fn fields(&self) -> PartnerFields {
        PartnerFields {
            name: self.name.clone(),
            phone: self.phone.clone(),
            document: self.document.clone(),
            types: self.types.clone(),
            state_registration: self.state_registration.clone(),
            address: self.address.clone(),
        }
    }

    pub(crate) fn update(&mut self, fields: PartnerFields) -> Result<(), DomainError> {
        let name = required_name(&fields.name)?;
        let types = valid_types(fields.types)?;
        let state_registration = valid_state_registration(fields.state_registration)?;
        self.normalized_name = normalize_name(&name);
        self.name = name;
        self.phone = fields.phone;
        self.document = fields.document;
        self.types = types;
        self.state_registration = state_registration;
        self.address = fields.address;
        Ok(())
    }

    pub(crate) fn remove(&mut self, at: DateTime<Utc>) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(at);
        }
    }
}

fn valid_types(types: Vec<PartnerType>) -> Result<Vec<PartnerType>, DomainError> {
    if types.is_empty() {
        return Err(DomainError::invalid(
            "types",
            "Informe ao menos um tipo de parceiro.",
        ));
    }
    let mut seen = HashSet::new();
    if !types.iter().all(|partner_type| seen.insert(*partner_type)) {
        return Err(DomainError::invalid("types", "Tipo de parceiro repetido."));
    }
    Ok(types)
}

fn valid_state_registration(value: Option<String>) -> Result<Option<String>, DomainError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let cleaned: String = value
        .chars()
        .filter(|c| !matches!(c, '.' | '-' | '/' | ' '))
        .collect::<String>()
        .to_uppercase();
    if cleaned.is_empty() {
        return Ok(None);
    }
    if cleaned != EXEMPT && !cleaned.chars().all(|c| c.is_ascii_digit()) {
        return Err(DomainError::invalid(
            "state_registration",
            "Inscrição estadual inválida. Use apenas números ou ISENTO.",
        ));
    }
    Ok(Some(cleaned))
}

#[cfg(test)]
pub(crate) mod tests {
    use shared_kernel::value_objects::AddressFields;

    use super::*;

    pub(crate) fn fields() -> PartnerFields {
        fields_with_document("52998224725")
    }

    pub(crate) fn fields_with_document(document: &str) -> PartnerFields {
        PartnerFields {
            name: "João da Silva".into(),
            phone: Phone::new("14999999999").unwrap(),
            document: Document::new(document).unwrap(),
            types: vec![PartnerType::Producer],
            state_registration: None,
            address: None,
        }
    }

    pub(crate) fn address() -> Address {
        Address::new(AddressFields {
            street: "Rua A".into(),
            number: "10".into(),
            complement: None,
            district: "Centro".into(),
            city: "Bauru".into(),
            city_code: "3506003".into(),
            state: "SP".into(),
            zip: "17010-000".into(),
        })
        .unwrap()
    }

    #[test]
    fn new_derives_the_normalized_name() {
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();

        assert_eq!(partner.name(), "João da Silva");
        assert_eq!(partner.normalized_name(), "joao da silva");
    }

    #[test]
    fn rejects_an_empty_name() {
        let result = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                name: "  ".into(),
                ..fields()
            },
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn rejects_no_types() {
        let result = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                types: Vec::new(),
                ..fields()
            },
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid { field: "types", .. })
        ));
    }

    #[test]
    fn rejects_duplicate_types() {
        let result = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                types: vec![PartnerType::Driver, PartnerType::Driver],
                ..fields()
            },
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid { field: "types", .. })
        ));
    }

    #[test]
    fn accepts_several_types() {
        let partner = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                types: vec![PartnerType::Producer, PartnerType::Customer],
                ..fields()
            },
        )
        .unwrap();

        assert_eq!(
            partner.types(),
            &[PartnerType::Producer, PartnerType::Customer]
        );
    }

    #[test]
    fn state_registration_keeps_only_digits() {
        let partner = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                state_registration: Some("123.456.789-012".into()),
                ..fields()
            },
        )
        .unwrap();

        assert_eq!(partner.state_registration(), Some("123456789012"));
    }

    #[test]
    fn state_registration_accepts_isento() {
        let partner = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                state_registration: Some("isento".into()),
                ..fields()
            },
        )
        .unwrap();

        assert_eq!(partner.state_registration(), Some("ISENTO"));
    }

    #[test]
    fn blank_state_registration_is_none() {
        let partner = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                state_registration: Some("  ".into()),
                ..fields()
            },
        )
        .unwrap();

        assert_eq!(partner.state_registration(), None);
    }

    #[test]
    fn rejects_a_state_registration_with_letters() {
        let result = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                state_registration: Some("12A45".into()),
                ..fields()
            },
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "state_registration",
                ..
            })
        ));
    }

    #[test]
    fn keeps_the_address() {
        let partner = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                address: Some(address()),
                ..fields()
            },
        )
        .unwrap();

        assert_eq!(partner.address(), Some(&address()));
    }

    #[test]
    fn update_keeps_the_old_values_when_invalid() {
        let mut partner = Partner::new(Uuid::now_v7(), fields()).unwrap();

        let result = partner.update(PartnerFields {
            name: "Outro".into(),
            types: Vec::new(),
            ..fields()
        });

        assert!(result.is_err());
        assert_eq!(partner.name(), "João da Silva");
    }

    #[test]
    fn restore_keeps_id_and_dates() {
        let id = Uuid::now_v7();
        let created_at = Utc::now();
        let partner =
            Partner::restore(id, Uuid::now_v7(), fields(), created_at, Some(created_at)).unwrap();

        assert_eq!(partner.id(), id);
        assert_eq!(partner.created_at(), created_at);
        assert_eq!(partner.deleted_at(), Some(created_at));
    }
}
