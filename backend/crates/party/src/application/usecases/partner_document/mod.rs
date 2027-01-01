pub mod list;
pub mod register;
pub mod remove;
pub mod update;

#[cfg(test)]
mod rules_tests;

use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{Address, AddressFields, Document};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::repositories::traits::partner_document_repository::{
    DocumentWriteKind, DocumentsWrite, PartnerDocumentRepository,
};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::application::usecases::partner::{address, document, state_registration};
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::entities::partner_document::{DocumentFields, PartnerDocument};
use crate::enterprise::entities::partner_documents::PartnerDocuments;
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;
use crate::enterprise::value_objects::partner::unit_name::UnitName;

pub const SEVERAL_DOCUMENTS_OPEN: bool = false;

const ENTITY: &str = "partner_document";

const READ_PERMISSION: &str = "partner:read";

const PERSONAL_FIELDS: [&str; 16] = [
    "/document",
    "/state_registration",
    "/unit_name",
    "/address/street",
    "/address/number",
    "/address/complement",
    "/address/district",
    "/address/zip",
    "/partner/document",
    "/partner/state_registration",
    "/partner/address/street",
    "/partner/address/number",
    "/partner/address/complement",
    "/partner/address/district",
    "/partner/address/zip",
    "/partner/name",
];

#[derive(Debug, Clone, Default)]
pub struct DocumentInput {
    pub unit_name: Option<String>,
    pub document: String,
    pub state_registration: Option<String>,
    pub address: Option<AddressFields>,
}

impl DocumentInput {
    fn fields(self) -> Result<DocumentFields, DomainError> {
        let document = document(Some(&self.document))?.ok_or_else(|| DomainError::Invalid {
            field: "document",
            message: "Informe o CPF ou CNPJ.".to_string(),
        })?;
        Ok(DocumentFields {
            unit_name: self
                .unit_name
                .as_deref()
                .map(UnitName::new)
                .transpose()?
                .flatten(),
            document,
            state_registration: state_registration(self.state_registration.as_deref())?,
            address: address(self.address)?,
        })
    }
}

fn address_json(address: Option<&Address>) -> serde_json::Value {
    address.map_or(serde_json::Value::Null, |address| {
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
    })
}

fn document_json(document: Option<&PartnerDocument>, partner: &Partner) -> serde_json::Value {
    json!({
        "id": document.map(PartnerDocument::id),
        "company_id": partner.company_id(),
        "partner_id": partner.id(),
        "unit_name": document.and_then(PartnerDocument::unit_name),
        "document": document.map(|document| document.document().as_str()),
        "state_registration": document
            .and_then(PartnerDocument::state_registration)
            .map(StateRegistration::as_str),
        "address": address_json(document.and_then(PartnerDocument::address)),
        "removed_at": document.and_then(PartnerDocument::removed_at),
        "partner": {
            "name": partner.name(),
            "document": partner.document().map(Document::as_str),
            "state_registration": partner.state_registration().map(StateRegistration::as_str),
            "address": address_json(partner.address()),
        },
    })
}

fn document_taken() -> UseCaseError {
    DomainError::Rule {
        code: "document_taken",
        message: "Já existe um parceiro com este CPF ou CNPJ nesta companhia.".to_string(),
    }
    .into()
}

pub fn carrier_single_document() -> UseCaseError {
    DomainError::Rule {
        code: "carrier_single_document",
        message: "Uma transportadora tem um CNPJ só. Cadastre a outra unidade separada."
            .to_string(),
    }
    .into()
}

/// A note finds its recipient by the number, so a partner with several CNPJs keeps the one of a
/// note on its way. The note of a partner with a single document follows his registration.
async fn ensure_not_in_use(
    fiscal_notes: &dyn FiscalNoteDirectory,
    set: &PartnerDocuments,
    document: &PartnerDocument,
) -> Result<(), UseCaseError> {
    if set.has_several()
        && fiscal_notes
            .is_being_sent_to(document.company_id(), document.document())
            .await?
    {
        return Err(DomainError::Rule {
            code: "document_in_use",
            message: "Este CNPJ está em uma nota que ainda está sendo enviada.".to_string(),
        }
        .into());
    }
    Ok(())
}

struct Documents {
    partner_repository: Arc<dyn PartnerRepository>,
    document_repository: Arc<dyn PartnerDocumentRepository>,
}

struct Change<'a> {
    action_name: &'a str,
    seen: Vec<(Uuid, i64)>,
    before: Option<&'a PartnerDocument>,
    document: &'a PartnerDocument,
    kind: DocumentWriteKind<'a>,
}

struct Loaded {
    partner: Partner,
    set: PartnerDocuments,
}

impl Documents {
    async fn load(&self, actor: &Actor, partner_id: Uuid) -> Result<Loaded, UseCaseError> {
        let partner = self
            .partner_repository
            .find_by_id(actor.company_id(), partner_id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let active = self
            .document_repository
            .list_by_partner(actor.company_id(), partner.id(), false)
            .await?;
        let set = PartnerDocuments::new(actor.company_id(), partner.id(), active);
        Ok(Loaded { partner, set })
    }

    async fn check_holder(
        &self,
        actor: &Actor,
        partner: &Partner,
        document: &Document,
    ) -> Result<(), UseCaseError> {
        let taken = self
            .document_repository
            .holder(actor.company_id(), document, partner.id())
            .await?
            .is_some();
        if taken {
            return Err(document_taken());
        }
        Ok(())
    }

    async fn write(
        &self,
        actor: &Actor,
        loaded: Loaded,
        change: Change<'_>,
    ) -> Result<(), UseCaseError> {
        let Change {
            action_name,
            seen,
            before,
            document,
            kind,
        } = change;
        let Loaded { mut partner, set } = loaded;
        let before_json = document_json(before, &partner);
        let mirror = set.mirror();
        partner.apply_mirror(&mirror);
        let action = ActionPerformed::new(actor, action_name, ENTITY, document.id())
            .before(before_json)
            .after(document_json(Some(document), &partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()])
            .read_permission(READ_PERMISSION);
        self.document_repository
            .write(DocumentsWrite {
                partner: &partner,
                seen,
                mirror: &mirror,
                document,
                kind,
                action: &action,
            })
            .await?;
        Ok(())
    }
}

fn check_version(document: &PartnerDocument, version: i64) -> Result<(), UseCaseError> {
    if document.version() != version {
        return Err(UseCaseError::Repository(RepositoryError::Conflict(
            "party.partner_documents".to_string(),
        )));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Arc;

    use shared_kernel::Actor;
    use shared_kernel::value_objects::{AddressFields, Document};
    use uuid::Uuid;

    use super::DocumentInput;
    use crate::application::repositories::fakes::partner_document_repository::FakePartnerDocumentRepository;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::partner::Partner;
    use crate::enterprise::entities::partner_document::{DocumentFields, PartnerDocument};
    use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

    pub struct Setup {
        pub company: Company,
        pub joao: Partner,
        pub partners: Arc<FakePartnerRepository>,
        pub documents: Arc<FakePartnerDocumentRepository>,
    }

    pub fn setup(stored: impl FnOnce(&Partner) -> Vec<PartnerDocument>) -> Setup {
        let company = company_owned_by(Uuid::now_v7());
        let joao = partner(company.id(), "Frangos Ltda", "11444777000161");
        let documents = Arc::new(FakePartnerDocumentRepository::with(stored(&joao)));
        let partners = Arc::new(FakePartnerRepository::with(vec![joao.clone()]));
        Setup {
            company,
            joao,
            partners,
            documents,
        }
    }

    pub fn clerk(company: &Company, permissions: &[&str]) -> Actor {
        restricted_in(company, Uuid::now_v7(), permissions)
    }

    pub fn stored(partner: &Partner, document: &str, ie: Option<&str>) -> PartnerDocument {
        PartnerDocument::new(
            partner.company_id(),
            partner.id(),
            DocumentFields {
                unit_name: None,
                document: Document::new(document).unwrap(),
                state_registration: ie.map(|value| StateRegistration::new(value).unwrap()),
                address: None,
            },
        )
    }

    pub fn input(document: &str, ie: Option<&str>) -> DocumentInput {
        DocumentInput {
            unit_name: None,
            document: document.to_string(),
            state_registration: ie.map(str::to_string),
            address: None,
        }
    }

    pub fn address_fields(city: &str) -> AddressFields {
        AddressFields {
            street: "Rua A".to_string(),
            number: "10".to_string(),
            complement: None,
            district: "Centro".to_string(),
            city: city.to_string(),
            city_code: "3506003".to_string(),
            state: "SP".to_string(),
            zip: "17010000".to_string(),
        }
    }
}
