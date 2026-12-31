use std::collections::HashSet;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, Document, PartnerType, Phone};
use uuid::Uuid;

use super::required_name;
use crate::enterprise::entities::partner_documents::{DocumentMirror, MirrorAddress};
use crate::enterprise::value_objects::partner::missing_field::MissingField;
use crate::enterprise::value_objects::partner::normalized_name::NormalizedName;
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::partner::phones::{PartnerPhone, PartnerPhones};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partner {
    id: Uuid,
    company_id: Uuid,
    name: String,
    normalized_name: NormalizedName,
    phones: PartnerPhones,
    document: Option<Document>,
    several_cnpjs: bool,
    person_kind: PersonKind,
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
    pub document: Option<Document>,
    /// He has more than one CNPJ: they are in his fiscal documents, and `document` is empty.
    pub several_cnpjs: bool,
    pub person_kind: Option<PersonKind>,
    pub types: Vec<PartnerType>,
    pub state_registration: Option<StateRegistration>,
    pub address: Option<Address>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Partner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        company_id: Uuid,
        name: &str,
        phones: PartnerPhones,
        document: Option<Document>,
        person_kind: Option<PersonKind>,
        types: Vec<PartnerType>,
        state_registration: Option<StateRegistration>,
        address: Option<Address>,
    ) -> Result<Self, DomainError> {
        let name = required_name(name)?;
        let person_kind = PersonKind::effective(document.as_ref(), person_kind)?;
        check_types(&types)?;

        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            normalized_name: NormalizedName::new(&name),
            name,
            phones,
            document,
            several_cnpjs: false,
            person_kind,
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
        let person_kind = match &record.document {
            Some(document) => PersonKind::of(document),
            None => PersonKind::effective(None, record.person_kind)?,
        };

        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            normalized_name: NormalizedName::new(&name),
            name,
            phones: record.phones,
            document: record.document,
            several_cnpjs: record.several_cnpjs,
            person_kind,
            types: record.types,
            state_registration: record.state_registration,
            address: record.address,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    /// Whether nothing changed since `registered`, a registration with the same data.
    pub fn is_as_registered(&self, registered: Self) -> bool {
        *self
            == Self {
                id: self.id,
                created_at: self.created_at,
                ..registered
            }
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

    pub fn document(&self) -> Option<&Document> {
        self.document.as_ref()
    }

    pub fn person_kind(&self) -> PersonKind {
        self.person_kind
    }

    pub fn missing_fields(&self) -> Vec<MissingField> {
        let mut missing = Vec::new();
        if self.document.is_none() && !self.several_cnpjs {
            missing.push(MissingField::Document);
        }
        if self.phone().is_none() {
            missing.push(MissingField::Phone);
        }
        missing
    }

    pub fn incomplete(&self) -> bool {
        !self.missing_fields().is_empty()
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

    pub fn change_document(
        &mut self,
        document: Option<Document>,
        person_kind: Option<PersonKind>,
    ) -> Result<(), DomainError> {
        let requested = match (&document, person_kind) {
            (None, None) => Some(self.person_kind),
            (_, requested) => requested,
        };
        self.person_kind = PersonKind::effective(document.as_ref(), requested)?;
        self.document = document;
        Ok(())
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

    pub fn apply_mirror(&mut self, mirror: &DocumentMirror) {
        if let Some(document) = &mirror.document {
            self.person_kind = PersonKind::of(document);
        }
        self.document = mirror.document.clone();
        self.state_registration = mirror.state_registration.clone();
        if let MirrorAddress::Set(address) = &mirror.address {
            self.address = address.clone();
        }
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
            Some(Document::new("52998224725").unwrap()),
            None,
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
            Some(Document::new("52998224725").unwrap()),
            None,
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
            document: source.document().cloned(),
            several_cnpjs: false,
            person_kind: None,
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
                document: source.document().cloned(),
                several_cnpjs: false,
                person_kind: None,
                types: vec![],
                state_registration: None,
                address: None,
                created_at: source.created_at(),
                deleted_at: None,
            })
            .is_err()
        );
    }

    fn bare(
        document: Option<&str>,
        person_kind: Option<PersonKind>,
        phones: PartnerPhones,
    ) -> Result<Partner, DomainError> {
        Partner::new(
            Uuid::now_v7(),
            "Sem Documento",
            phones,
            document.map(|document| Document::new(document).unwrap()),
            person_kind,
            vec![PartnerType::Producer],
            None,
            None,
        )
    }

    #[test]
    fn a_partner_without_document_and_phone_is_incomplete_and_keeps_the_kind_given() {
        let partner = bare(None, Some(PersonKind::Company), PartnerPhones::empty()).unwrap();

        assert_eq!(partner.document(), None);
        assert_eq!(partner.person_kind(), PersonKind::Company);
        assert_eq!(
            partner.missing_fields(),
            [MissingField::Document, MissingField::Phone]
        );
        assert!(partner.incomplete());
    }

    #[test]
    fn missing_fields_lists_only_what_is_missing_in_order() {
        let with_phone = PartnerPhones::single(Phone::new("+5514999999999").unwrap());
        let no_document = bare(None, Some(PersonKind::Individual), with_phone.clone()).unwrap();
        let no_phone = bare(Some("52998224725"), None, PartnerPhones::empty()).unwrap();
        let complete = bare(Some("52998224725"), None, with_phone).unwrap();

        assert_eq!(no_document.missing_fields(), [MissingField::Document]);
        assert_eq!(no_phone.missing_fields(), [MissingField::Phone]);
        assert!(complete.missing_fields().is_empty());
        assert!(!complete.incomplete());
    }

    #[test]
    fn without_a_document_the_kind_is_required_and_with_one_it_must_agree() {
        assert!(matches!(
            bare(None, None, PartnerPhones::empty()),
            Err(DomainError::Invalid {
                field: "person_kind",
                ..
            })
        ));
        assert!(matches!(
            bare(
                Some("52998224725"),
                Some(PersonKind::Company),
                PartnerPhones::empty()
            ),
            Err(DomainError::Invalid {
                field: "document",
                ..
            })
        ));
        assert_eq!(
            bare(Some("11222333000181"), None, PartnerPhones::empty())
                .unwrap()
                .person_kind(),
            PersonKind::Company
        );
    }

    #[test]
    fn clearing_the_document_keeps_the_kind_and_filling_it_completes_the_partner() {
        let phone = PartnerPhones::single(Phone::new("+5514999999999").unwrap());
        let mut partner = bare(Some("11222333000181"), None, phone).unwrap();

        partner.change_document(None, None).unwrap();
        assert_eq!(partner.person_kind(), PersonKind::Company);
        assert_eq!(partner.missing_fields(), [MissingField::Document]);

        partner
            .change_document(Some(Document::new("52998224725").unwrap()), None)
            .unwrap();
        assert_eq!(partner.person_kind(), PersonKind::Individual);
        assert!(!partner.incomplete());
    }

    #[test]
    fn change_document_refuses_a_disagreeing_kind_and_keeps_the_old_values() {
        let mut partner = bare(Some("52998224725"), None, PartnerPhones::empty()).unwrap();

        assert!(
            partner
                .change_document(
                    Some(Document::new("11222333000181").unwrap()),
                    Some(PersonKind::Individual)
                )
                .is_err()
        );
        assert_eq!(partner.document().unwrap().as_str(), "52998224725");
        assert_eq!(partner.person_kind(), PersonKind::Individual);

        partner
            .change_document(None, Some(PersonKind::Company))
            .unwrap();
        assert_eq!(partner.person_kind(), PersonKind::Company);
    }

    #[test]
    fn restore_derives_the_kind_from_the_document_and_needs_one_without_it() {
        let source = bare(Some("52998224725"), None, PartnerPhones::empty()).unwrap();
        let record = |document: Option<Document>, person_kind| PartnerRecord {
            id: source.id(),
            company_id: source.company_id(),
            name: source.name().to_string(),
            phones: PartnerPhones::empty(),
            document,
            several_cnpjs: false,
            person_kind,
            types: vec![PartnerType::Producer],
            state_registration: None,
            address: None,
            created_at: source.created_at(),
            deleted_at: None,
        };

        let legacy = Partner::restore(record(source.document().cloned(), None)).unwrap();
        assert_eq!(legacy.person_kind(), PersonKind::Individual);
        let drifted = Partner::restore(record(
            source.document().cloned(),
            Some(PersonKind::Company),
        ))
        .unwrap();
        assert_eq!(drifted.person_kind(), PersonKind::Individual);
        let without = Partner::restore(record(None, Some(PersonKind::Company))).unwrap();
        assert_eq!(without.person_kind(), PersonKind::Company);
        assert!(Partner::restore(record(None, None)).is_err());
    }

    #[test]
    fn a_partner_with_several_cnpjs_misses_no_document() {
        let restored = |several_cnpjs, phones| {
            Partner::restore(PartnerRecord {
                id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
                name: "Cerealista Exemplo".to_string(),
                phones,
                document: None,
                several_cnpjs,
                person_kind: Some(PersonKind::Company),
                types: vec![PartnerType::Customer],
                state_registration: None,
                address: None,
                created_at: Utc::now(),
                deleted_at: None,
            })
            .unwrap()
        };
        let phone = PartnerPhones::single(Phone::new("+5514999999999").unwrap());

        assert!(!restored(true, phone.clone()).incomplete());
        assert_eq!(
            restored(true, PartnerPhones::empty()).missing_fields(),
            [MissingField::Phone]
        );
        assert_eq!(
            restored(false, phone).missing_fields(),
            [MissingField::Document]
        );
    }

    #[test]
    fn a_mirror_with_a_document_sets_it_its_ie_its_kind_and_its_address() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();
        let cnpj = Document::new("11444777000161").unwrap();
        let address = shared_kernel::value_objects::Address::new(
            shared_kernel::value_objects::AddressFields {
                street: "Rua A".to_string(),
                number: "1".to_string(),
                complement: None,
                district: "Centro".to_string(),
                city: "Bauru".to_string(),
                city_code: "3506003".to_string(),
                state: "SP".to_string(),
                zip: "17010000".to_string(),
            },
        )
        .unwrap();

        partner.apply_mirror(&DocumentMirror {
            document: Some(cnpj.clone()),
            state_registration: Some(StateRegistration::new("123").unwrap()),
            address: MirrorAddress::Set(Some(address.clone())),
        });

        assert_eq!(partner.document(), Some(&cnpj));
        assert_eq!(partner.person_kind(), PersonKind::Company);
        assert_eq!(partner.state_registration().unwrap().as_str(), "123");
        assert_eq!(partner.address(), Some(&address));
    }

    #[test]
    fn an_empty_mirror_clears_the_document_and_ie_keeping_the_kind_and_address() {
        let mut partner = new_partner("João", vec![PartnerType::Producer]).unwrap();
        partner.change_state_registration(Some(StateRegistration::new("ISENTO").unwrap()));

        partner.apply_mirror(&DocumentMirror {
            document: None,
            state_registration: None,
            address: MirrorAddress::Keep,
        });

        assert_eq!(partner.document(), None);
        assert_eq!(partner.state_registration(), None);
        assert_eq!(partner.person_kind(), PersonKind::Individual);
    }
}
