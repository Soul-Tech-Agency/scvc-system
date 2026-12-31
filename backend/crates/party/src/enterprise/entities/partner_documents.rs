use shared_kernel::DomainError;
use shared_kernel::value_objects::{Address, Document, DocumentKind};
use uuid::Uuid;

use crate::enterprise::entities::partner_document::{DocumentFields, PartnerDocument};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

const EXEMPT: &str = "ISENTO";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirrorAddress {
    Keep,
    Set(Option<Address>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentMirror {
    pub document: Option<Document>,
    pub state_registration: Option<StateRegistration>,
    pub address: MirrorAddress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDocuments {
    company_id: Uuid,
    partner_id: Uuid,
    active: Vec<PartnerDocument>,
}

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

fn registration_key(state_registration: Option<&StateRegistration>) -> &str {
    match state_registration.map(StateRegistration::as_str) {
        None | Some(EXEMPT) => "",
        Some(digits) => digits,
    }
}

impl PartnerDocuments {
    pub fn new(company_id: Uuid, partner_id: Uuid, documents: Vec<PartnerDocument>) -> Self {
        let mut active: Vec<PartnerDocument> = documents
            .into_iter()
            .filter(|document| {
                document.is_active()
                    && document.company_id() == company_id
                    && document.partner_id() == partner_id
            })
            .collect();
        active.sort_by(PartnerDocument::display_order);
        Self {
            company_id,
            partner_id,
            active,
        }
    }

    #[cfg(test)]
    pub fn active(&self) -> &[PartnerDocument] {
        &self.active
    }

    pub fn has_several(&self) -> bool {
        self.active.len() > 1
    }

    pub fn seen(&self) -> Vec<(Uuid, i64)> {
        let mut seen: Vec<(Uuid, i64)> = self
            .active
            .iter()
            .map(|document| (document.id(), document.version()))
            .collect();
        seen.sort();
        seen
    }

    pub fn find(&self, id: Uuid) -> Option<&PartnerDocument> {
        self.active.iter().find(|document| document.id() == id)
    }

    pub fn register(
        &mut self,
        fields: DocumentFields,
        several_open: bool,
    ) -> Result<PartnerDocument, DomainError> {
        if !several_open && !self.active.is_empty() {
            return Err(rule(
                "partner_documents_not_open",
                "Mais de um documento por parceiro estará disponível em breve.",
            ));
        }
        self.check_fits(&fields, None)?;
        let document = PartnerDocument::new(self.company_id, self.partner_id, fields);
        self.active.push(document.clone());
        self.active.sort_by(PartnerDocument::display_order);
        Ok(document)
    }

    pub fn update(&mut self, id: Uuid, fields: DocumentFields) -> Result<bool, DomainError> {
        self.check_fits(&fields, Some(id))?;
        let Some(document) = self.active.iter_mut().find(|document| document.id() == id) else {
            return Ok(false);
        };
        if document.fields() == &fields {
            return Ok(false);
        }
        document.change(fields);
        self.active.sort_by(PartnerDocument::display_order);
        Ok(true)
    }

    pub fn remove(&mut self, id: Uuid) -> Option<PartnerDocument> {
        let position = self
            .active
            .iter()
            .position(|document| document.id() == id)?;
        let mut removed = self.active.remove(position);
        removed.remove();
        Some(removed)
    }

    pub fn mirror(&self) -> DocumentMirror {
        match self.active.as_slice() {
            [] => DocumentMirror {
                document: None,
                state_registration: None,
                address: MirrorAddress::Keep,
            },
            [only] => DocumentMirror {
                document: Some(only.document().clone()),
                state_registration: only.state_registration().cloned(),
                address: only.address().map_or(MirrorAddress::Keep, |address| {
                    MirrorAddress::Set(Some(address.clone()))
                }),
            },
            [first, ..] if first.kind() == DocumentKind::Cpf => DocumentMirror {
                document: Some(first.document().clone()),
                state_registration: None,
                address: MirrorAddress::Keep,
            },
            _ => DocumentMirror {
                document: None,
                state_registration: None,
                address: MirrorAddress::Keep,
            },
        }
    }

    fn check_fits(&self, fields: &DocumentFields, except: Option<Uuid>) -> Result<(), DomainError> {
        let mut others = self
            .active
            .iter()
            .filter(|document| Some(document.id()) != except)
            .peekable();
        let Some(first) = others.peek() else {
            return Ok(());
        };
        if first.root() != fields.document.root() {
            return Err(match fields.document.kind() {
                DocumentKind::Cnpj => rule(
                    "document_root_mismatch",
                    "O CNPJ deve ter a mesma raiz (8 primeiros dígitos) do parceiro.",
                ),
                DocumentKind::Cpf => rule(
                    "document_root_mismatch",
                    "O CPF deve ser o mesmo dos outros documentos do parceiro.",
                ),
            });
        }
        let key = registration_key(fields.state_registration.as_ref());
        for other in others {
            match fields.document.kind() {
                DocumentKind::Cnpj if other.document() == &fields.document => {
                    return Err(rule(
                        "document_taken",
                        "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
                    ));
                }
                DocumentKind::Cpf if registration_key(other.state_registration()) == key => {
                    return Err(rule(
                        "state_registration_taken",
                        "Este CPF já tem um documento com esta inscrição estadual.",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::AddressFields;

    use super::*;

    fn fields(document: &str, ie: Option<&str>) -> DocumentFields {
        DocumentFields {
            unit_name: None,
            document: Document::new(document).unwrap(),
            state_registration: ie.map(|value| StateRegistration::new(value).unwrap()),
            address: None,
        }
    }

    fn address(city: &str) -> Address {
        Address::new(AddressFields {
            street: "Rua A".to_string(),
            number: "1".to_string(),
            complement: None,
            district: "Centro".to_string(),
            city: city.to_string(),
            city_code: "3506003".to_string(),
            state: "SP".to_string(),
            zip: "17010000".to_string(),
        })
        .unwrap()
    }

    fn empty() -> PartnerDocuments {
        PartnerDocuments::new(Uuid::now_v7(), Uuid::now_v7(), Vec::new())
    }

    fn with(entries: &[(&str, Option<&str>)]) -> PartnerDocuments {
        let mut set = empty();
        for (document, ie) in entries {
            set.register(fields(document, *ie), true).unwrap();
        }
        set
    }

    fn root(set: &PartnerDocuments) -> Option<&str> {
        set.active().first().map(PartnerDocument::root)
    }

    fn code_of(error: DomainError) -> &'static str {
        match error {
            DomainError::Rule { code, .. } => code,
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn a_partner_without_documents_receives_a_first_document_of_either_kind() {
        let mut cpf = empty();
        let mut cnpj = empty();

        cpf.register(fields("52998224725", None), false).unwrap();
        cnpj.register(fields("11444777000161", None), false)
            .unwrap();

        assert_eq!(root(&cpf), Some("52998224725"));
        assert_eq!(root(&cnpj), Some("11444777"));
    }

    #[test]
    fn a_second_document_is_refused_while_several_are_not_open() {
        let mut set = with(&[("11444777000161", None)]);

        let error = set
            .register(fields("11444777000242", None), false)
            .unwrap_err();

        assert_eq!(code_of(error), "partner_documents_not_open");
        assert_eq!(set.active().len(), 1);
    }

    #[test]
    fn a_cnpj_of_another_root_is_refused() {
        let mut set = with(&[("11444777000161", None)]);

        match set.register(fields("11222333000181", None), true) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "document_root_mismatch");
                assert_eq!(
                    message,
                    "O CNPJ deve ter a mesma raiz (8 primeiros dígitos) do parceiro."
                );
            }
            other => panic!("expected the root rule, got {other:?}"),
        }
    }

    #[test]
    fn a_cpf_on_a_cnpj_partner_is_refused() {
        let mut set = with(&[("11444777000161", None)]);

        let error = set.register(fields("52998224725", None), true).unwrap_err();

        assert_eq!(code_of(error), "document_root_mismatch");
    }

    #[test]
    fn another_cpf_on_a_cpf_partner_is_refused() {
        let mut set = with(&[("52998224725", Some("123"))]);

        let error = set
            .register(fields("11144477735", Some("456")), true)
            .unwrap_err();

        assert_eq!(code_of(error), "document_root_mismatch");
    }

    #[test]
    fn the_same_cnpj_twice_is_refused() {
        let mut set = with(&[("11444777000161", Some("123"))]);

        let error = set
            .register(fields("11444777000161", Some("456")), true)
            .unwrap_err();

        assert_eq!(code_of(error), "document_taken");
    }

    #[test]
    fn a_cpf_takes_one_document_per_numeric_ie() {
        let mut set = with(&[("52998224725", Some("123"))]);

        set.register(fields("52998224725", Some("456")), true)
            .unwrap();
        match set.register(fields("52998224725", Some("123")), true) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "state_registration_taken");
                assert_eq!(
                    message,
                    "Este CPF já tem um documento com esta inscrição estadual."
                );
            }
            other => panic!("expected the IE rule, got {other:?}"),
        }
    }

    #[test]
    fn a_cpf_takes_at_most_one_document_without_ie_or_exempt() {
        let mut set = with(&[("52998224725", None)]);

        let error = set
            .register(fields("52998224725", Some("ISENTO")), true)
            .unwrap_err();

        assert_eq!(code_of(error), "state_registration_taken");
    }

    #[test]
    fn an_update_is_checked_against_the_other_documents_only() {
        let mut set = with(&[("52998224725", Some("123")), ("52998224725", Some("456"))]);
        let id = set.active()[0].id();

        assert!(set.update(id, fields("52998224725", Some("789"))).unwrap());
        let error = set
            .update(id, fields("52998224725", Some("456")))
            .unwrap_err();

        assert_eq!(code_of(error), "state_registration_taken");
    }

    #[test]
    fn the_only_document_may_change_to_another_root() {
        let mut set = with(&[("11444777000161", None)]);
        let id = set.active()[0].id();

        assert!(set.update(id, fields("11222333000181", None)).unwrap());
        assert_eq!(root(&set), Some("11222333"));
    }

    #[test]
    fn an_update_that_changes_nothing_is_no_change() {
        let mut set = with(&[("11444777000161", Some("123"))]);
        let id = set.active()[0].id();

        assert!(
            !set.update(id, fields("11444777000161", Some("123")))
                .unwrap()
        );
    }

    #[test]
    fn removing_a_document_marks_it_removed_and_drops_it_from_the_active() {
        let mut set = with(&[("11444777000161", None)]);
        let id = set.active()[0].id();

        let removed = set.remove(id).unwrap();

        assert!(!removed.is_active());
        assert!(set.active().is_empty());
        assert_eq!(root(&set), None);
        assert!(set.remove(id).is_none());
    }

    #[test]
    fn the_mirror_of_no_document_is_empty_and_keeps_the_address() {
        assert_eq!(
            empty().mirror(),
            DocumentMirror {
                document: None,
                state_registration: None,
                address: MirrorAddress::Keep,
            }
        );
    }

    #[test]
    fn the_mirror_of_one_document_is_that_document_with_its_ie_and_address() {
        let mut set = empty();
        let mut only = fields("11444777000161", Some("123"));
        only.address = Some(address("Bauru"));
        set.register(only, false).unwrap();

        assert_eq!(
            set.mirror(),
            DocumentMirror {
                document: Some(Document::new("11444777000161").unwrap()),
                state_registration: Some(StateRegistration::new("123").unwrap()),
                address: MirrorAddress::Set(Some(address("Bauru"))),
            }
        );
    }

    #[test]
    fn the_mirror_of_one_document_without_address_keeps_the_partner_address() {
        let set = with(&[("11444777000161", Some("123"))]);

        assert_eq!(set.mirror().address, MirrorAddress::Keep);
        assert_eq!(
            set.mirror().state_registration,
            Some(StateRegistration::new("123").unwrap())
        );
    }

    #[test]
    fn the_seen_versions_are_the_active_documents_sorted() {
        let set = with(&[("52998224725", Some("123")), ("52998224725", Some("456"))]);
        let mut expected: Vec<(Uuid, i64)> = set
            .active()
            .iter()
            .map(|document| (document.id(), document.version()))
            .collect();
        expected.sort();

        assert_eq!(set.seen(), expected);
    }

    #[test]
    fn the_mirror_of_several_cpf_documents_is_the_cpf_without_ie() {
        let set = with(&[("52998224725", Some("123")), ("52998224725", Some("456"))]);

        assert_eq!(
            set.mirror(),
            DocumentMirror {
                document: Some(Document::new("52998224725").unwrap()),
                state_registration: None,
                address: MirrorAddress::Keep,
            }
        );
    }

    #[test]
    fn the_mirror_of_several_cnpj_documents_is_empty() {
        let set = with(&[("11444777000161", None), ("11444777000242", None)]);

        assert_eq!(
            set.mirror(),
            DocumentMirror {
                document: None,
                state_registration: None,
                address: MirrorAddress::Keep,
            }
        );
    }

    #[test]
    fn keeps_only_the_active_documents_of_its_own_partner() {
        let company_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        let mut removed =
            PartnerDocument::new(company_id, partner_id, fields("11444777000161", None));
        removed.remove();
        let other =
            PartnerDocument::new(company_id, Uuid::now_v7(), fields("11444777000242", None));
        let own = PartnerDocument::new(company_id, partner_id, fields("11444777000323", None));

        let set = PartnerDocuments::new(company_id, partner_id, vec![removed, other, own.clone()]);

        assert_eq!(set.active(), [own]);
    }
}
