use std::collections::HashSet;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, Document, PartnerType, Phone};
use uuid::Uuid;

use super::required_name;
use crate::enterprise::value_objects::partner::normalized_name::NormalizedName;
use crate::enterprise::value_objects::partner::phones::{PartnerPhone, PartnerPhones};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partner {
    id: Uuid,
    company_id: Uuid,
    name: String,
    normalized_name: NormalizedName,
    phones: PartnerPhones,
    document: Document,
    types: Vec<PartnerType>,
    state_registration: Option<StateRegistration>,
    address: Option<Address>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct PartnerRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub phones: PartnerPhones,
    pub document: Document,
    pub types: Vec<PartnerType>,
    pub state_registration: Option<StateRegistration>,
    pub address: Option<Address>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Partner {
    pub fn new(
        company_id: Uuid,
        name: &str,
        phones: PartnerPhones,
        document: Document,
        types: Vec<PartnerType>,
        state_registration: Option<StateRegistration>,
        address: Option<Address>,
    ) -> Result<Self, DomainError> {
        let name = required_name(name)?;
        check_types(&types)?;

        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            normalized_name: NormalizedName::new(&name),
            name,
            phones,
            document,
            types,
            state_registration,
            address,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: PartnerRecord) -> Result<Self, DomainError> {
        let name = required_name(&record.name)?;
        check_types(&record.types)?;

        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            normalized_name: NormalizedName::new(&name),
            name,
            phones: record.phones,
            document: record.document,
            types: record.types,
            state_registration: record.state_registration,
            address: record.address,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn normalized_name(&self) -> &NormalizedName {
        &self.normalized_name
    }

    /// The principal phone; `None` when the partner has no phone.
    pub fn phone(&self) -> Option<&Phone> {
        self.phones.main().map(PartnerPhone::phone)
    }

    pub fn phones(&self) -> &PartnerPhones {
        &self.phones
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn types(&self) -> &[PartnerType] {
        &self.types
    }

    pub fn state_registration(&self) -> Option<&StateRegistration> {
        self.state_registration.as_ref()
    }

    pub fn address(&self) -> Option<&Address> {
        self.address.as_ref()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        let name = required_name(name)?;
        self.normalized_name = NormalizedName::new(&name);
        self.name = name;
        Ok(())
    }

    pub fn change_phone(&mut self, phone: Phone) -> Result<(), DomainError> {
        self.phones = self.phones.with_main(phone)?;
        Ok(())
    }

    pub fn change_phones(&mut self, phones: PartnerPhones) {
        self.phones = phones;
    }

    pub fn change_document(&mut self, document: Document) {
        self.document = document;
    }

    pub fn change_types(&mut self, types: Vec<PartnerType>) -> Result<(), DomainError> {
        check_types(&types)?;
        self.types = types;
        Ok(())
    }

    pub fn change_state_registration(&mut self, state_registration: Option<StateRegistration>) {
        self.state_registration = state_registration;
    }

    pub fn change_address(&mut self, address: Option<Address>) {
        self.address = address;
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

fn check_types(types: &[PartnerType]) -> Result<(), DomainError> {
    if types.is_empty() {
        return Err(DomainError::Invalid {
            field: "types",
            message: "Informe pelo menos um tipo de parceiro.".to_string(),
        });
    }

    let mut seen = HashSet::new();
    if !types.iter().all(|partner_type| seen.insert(partner_type)) {
        return Err(DomainError::Invalid {
            field: "types",
            message: "Tipo de parceiro repetido.".to_string(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_partner(name: &str, types: Vec<PartnerType>) -> Result<Partner, DomainError> {
        Partner::new(
            Uuid::now_v7(),
            name,
            PartnerPhones::single(Phone::new("+5514999999999").unwrap()),
            Document::new("52998224725").unwrap(),
            types,
            None,
            None,
        )
    }

    #[test]
    fn derives_the_normalized_name() {
        let partner = new_partner(" JOÃO da Silva ", vec![PartnerType::Producer]).unwrap();

        assert_eq!(partner.name(), "JOÃO da Silva");
        assert_eq!(partner.normalized_name().as_str(), "joao da silva");
    }

    #[test]
    fn rejects_an_empty_name() {
        assert!(matches!(
            new_partner(" ", vec![PartnerType::Producer]),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn needs_at_least_one_type() {
        assert!(matches!(
            new_partner("João", vec![]),
            Err(DomainError::Invalid { field: "types", .. })
        ));
    }

    #[test]
    fn rejects_duplicated_types() {
        assert!(matches!(
            new_partner("João", vec![PartnerType::Producer, PartnerType::Producer]),
            Err(DomainError::Invalid { field: "types", .. })
        ));
    }

    #[test]
    fn accepts_several_types() {
        let partner =
            new_partner("João", vec![PartnerType::Producer, PartnerType::Driver]).unwrap();

        assert_eq!(
            partner.types(),
            &[PartnerType::Producer, PartnerType::Driver]
        );
    }

    #[test]
    fn accepts_an_employee_or_a_supplier_alone_and_rejects_either_twice() {
        for partner_type in [PartnerType::Employee, PartnerType::Supplier] {
            let partner = new_partner("Loja B", vec![partner_type]).unwrap();

            assert_eq!(partner.types(), &[partner_type]);
            assert!(matches!(
                new_partner("Loja B", vec![partner_type, partner_type]),
                Err(DomainError::Invalid { field: "types", .. })
            ));
        }
    }

    #[test]
    fn rename_updates_the_normalized_name() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();

        partner.rename("Conceição").unwrap();

        assert_eq!(partner.normalized_name().as_str(), "conceicao");
    }

    #[test]
    fn change_types_keeps_the_old_ones_when_invalid() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();

        assert!(partner.change_types(vec![]).is_err());
        assert_eq!(partner.types(), &[PartnerType::Producer]);
    }

    #[test]
    fn a_new_partner_is_not_removed_and_keeps_its_company() {
        let company_id = Uuid::now_v7();
        let partner = Partner::new(
            company_id,
            "João",
            PartnerPhones::single(Phone::new("+5514999999999").unwrap()),
            Document::new("52998224725").unwrap(),
            vec![PartnerType::Customer],
            None,
            None,
        )
        .unwrap();

        assert_eq!(partner.company_id(), company_id);
        assert_eq!(partner.deleted_at(), None);
        assert_eq!(partner.state_registration(), None);
        assert_eq!(partner.address(), None);
    }

    #[test]
    fn accepts_every_partner_type_at_once() {
        let partner = new_partner(
            "Tudo",
            vec![
                PartnerType::Customer,
                PartnerType::Producer,
                PartnerType::Carrier,
                PartnerType::GrainMerchant,
                PartnerType::Driver,
                PartnerType::Broker,
                PartnerType::Employee,
                PartnerType::Supplier,
            ],
        )
        .unwrap();

        assert_eq!(partner.types().len(), 8);
    }

    #[test]
    fn rename_rejects_an_empty_name_and_keeps_the_old_one() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();

        assert!(partner.rename(" ").is_err());
        assert_eq!(partner.name(), "João");
        assert_eq!(partner.normalized_name().as_str(), "joao");
    }

    #[test]
    fn change_types_rejects_duplicates_and_keeps_the_old_ones() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();

        assert!(
            partner
                .change_types(vec![PartnerType::Driver, PartnerType::Driver])
                .is_err()
        );
        assert_eq!(partner.types(), &[PartnerType::Producer]);
    }

    #[test]
    fn remove_sets_deleted_at_once() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();

        partner.remove();
        let removed_at = partner.deleted_at();
        partner.remove();

        assert!(removed_at.is_some());
        assert_eq!(partner.deleted_at(), removed_at);
    }

    #[test]
    fn the_state_registration_and_the_address_can_be_cleared() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();
        partner.change_state_registration(Some(StateRegistration::new("ISENTO").unwrap()));
        partner.change_state_registration(None);
        partner.change_address(None);

        assert_eq!(partner.state_registration(), None);
        assert_eq!(partner.address(), None);
    }

    #[test]
    fn restore_derives_the_normalized_name_again() {
        let source = new_partner("JOÃO da Silva", vec![PartnerType::Producer]).unwrap();

        let restored = Partner::restore(PartnerRecord {
            id: source.id(),
            company_id: source.company_id(),
            name: source.name().to_string(),
            phones: source.phones().clone(),
            document: source.document().clone(),
            types: source.types().to_vec(),
            state_registration: None,
            address: None,
            created_at: source.created_at(),
            deleted_at: None,
        })
        .unwrap();

        assert_eq!(restored, source);
    }

    #[test]
    fn restore_rejects_a_partner_without_types() {
        let source = new_partner("João", vec![PartnerType::Producer]).unwrap();

        assert!(
            Partner::restore(PartnerRecord {
                id: source.id(),
                company_id: source.company_id(),
                name: source.name().to_string(),
                phones: source.phones().clone(),
                document: source.document().clone(),
                types: vec![],
                state_registration: None,
                address: None,
                created_at: source.created_at(),
                deleted_at: None,
            })
            .is_err()
        );
    }
}
