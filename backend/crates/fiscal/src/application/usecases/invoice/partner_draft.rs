use std::sync::Arc;

use shared_kernel::nfe::CompanyRole;
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::file_content::file_bytes;
use super::payroll::ensure_visible;
use crate::application::gateways::note_reader::NoteReader;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::{PartnerDirectory, PartnerRef};
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::import::analysis::{counterpart, counterpart_from};
use crate::application::usecases::import::read_note;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::entities::invoice_import::CounterpartFacts;
use crate::enterprise::value_objects::import::ISSUED_BY_SYSTEM;
use crate::enterprise::value_objects::invoice::FileKind;

pub struct PartnerDraftRequest {
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDraftResponse {
    pub partner: Option<PartnerRef>,
    pub partner_draft: Option<CounterpartFacts>,
}

pub struct PartnerDraftUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    partners: Arc<dyn PartnerDirectory>,
    finance: Arc<dyn FinanceDirectory>,
    reader: Arc<dyn NoteReader>,
    file_storage: Arc<dyn FileStorage>,
}

fn counterpart_document(invoice: &Invoice, role: CompanyRole) -> Option<Document> {
    match role {
        CompanyRole::Recipient => Some(invoice.issuer_document().clone()),
        CompanyRole::Issuer => invoice.recipient_document().cloned(),
    }
}

impl PartnerDraftUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        partners: Arc<dyn PartnerDirectory>,
        finance: Arc<dyn FinanceDirectory>,
        reader: Arc<dyn NoteReader>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            invoice_repository,
            partners,
            finance,
            reader,
            file_storage,
        }
    }

    async fn draft_from_xml(
        &self,
        company_id: Uuid,
        invoice: &Invoice,
        role: CompanyRole,
    ) -> Result<Option<CounterpartFacts>, UseCaseError> {
        let Some(stored) = self
            .invoice_repository
            .file(company_id, invoice.id(), FileKind::ReceivedXml)
            .await?
        else {
            return Ok(None);
        };
        let bytes = file_bytes(self.file_storage.as_ref(), invoice.id(), stored).await?;
        Ok(match read_note(self.reader.clone(), bytes.bytes).await? {
            Ok((data, _)) => counterpart(&data, role),
            Err(_) => None,
        })
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PartnerDraftRequest,
    ) -> Result<PartnerDraftResponse, UseCaseError> {
        actor.require("invoice:read")?;
        let company_id = actor.company_id();
        let invoice = self
            .invoice_repository
            .find_by_id(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        ensure_visible(self.finance.as_ref(), actor, &invoice).await?;
        if !invoice.is_received() {
            return Err(UseCaseError::Domain(DomainError::Invalid {
                field: "id",
                message: ISSUED_BY_SYSTEM.to_string(),
            }));
        }
        let details = self
            .invoice_repository
            .details(company_id, &[invoice.id()])
            .await?
            .remove(&invoice.id());
        let role = match details
            .as_ref()
            .map(|details| details.company_role.as_str())
        {
            Some("issuer") => CompanyRole::Issuer,
            _ => CompanyRole::Recipient,
        };
        let Some(document) = counterpart_document(&invoice, role) else {
            return Ok(PartnerDraftResponse {
                partner: None,
                partner_draft: None,
            });
        };
        let found = self
            .partners
            .by_documents(company_id, std::slice::from_ref(&document))
            .await?;
        let partner = found
            .iter()
            .filter(|partner| partner.document == document)
            .min_by_key(|partner| partner.removed)
            .cloned();
        if partner.is_some() {
            return Ok(PartnerDraftResponse {
                partner,
                partner_draft: None,
            });
        }
        let draft = match self.draft_from_xml(company_id, &invoice, role).await? {
            Some(facts) if facts.document == document.as_str() => facts,
            _ => counterpart_from(
                &document,
                (role == CompanyRole::Recipient).then(|| invoice.issuer_name()),
                role,
            ),
        };
        Ok(PartnerDraftResponse {
            partner: None,
            partner_draft: Some(draft),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;
    use shared_kernel::value_objects::PAYROLL_READ;

    use super::*;
    use crate::application::gateways::fakes::note_reader::FakeNoteReader;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::finance_directory::OperationRef;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, date, document, member, received_data,
    };
    use crate::application::usecases::import::tests::{SUPPLIER_CNPJ, nfe_key, xml};
    use crate::enterprise::entities::invoice::{IssuedDraft, ReceivedData};
    use crate::enterprise::value_objects::invoice::{InvoiceOperation, OperationKind};
    use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

    fn supplier_note(company_id: Uuid, operation: Option<InvoiceOperation>) -> Invoice {
        Invoice::received(
            company_id,
            ReceivedData {
                access_key: Some(nfe_key(SUPPLIER_CNPJ, 7)),
                issuer_document: document(SUPPLIER_CNPJ),
                issuer_name: "AGROPECUARIA SAO JOAO LTDA".to_string(),
                ..received_data(1)
            },
            operation,
        )
        .unwrap()
    }

    fn usecase(
        invoices: FakeInvoiceRepository,
        partners: FakePartnerDirectory,
        finance: FakeFinanceDirectory,
    ) -> PartnerDraftUseCase {
        PartnerDraftUseCase::new(
            Arc::new(invoices),
            Arc::new(partners),
            Arc::new(finance),
            Arc::new(FakeNoteReader::default()),
            Arc::new(InMemoryFileStorage::default()),
        )
    }

    fn reader(company_id: Uuid) -> Actor {
        member(company_id, &["invoice:read"])
    }

    fn partner(removed: bool) -> PartnerRef {
        PartnerRef {
            id: Uuid::now_v7(),
            name: "Agropecuária São João".to_string(),
            document: document(SUPPLIER_CNPJ),
            removed,
        }
    }

    #[tokio::test]
    async fn a_known_partner_is_answered_and_a_live_one_wins_over_a_removed_one() {
        let company_id = Uuid::now_v7();
        let note = supplier_note(company_id, None);
        let live = partner(false);
        let partners = FakePartnerDirectory::default()
            .with_ref(company_id, partner(true))
            .with_ref(company_id, live.clone());

        let answer = usecase(
            FakeInvoiceRepository::with(vec![note.clone()]),
            partners,
            FakeFinanceDirectory::default(),
        )
        .handle(&reader(company_id), PartnerDraftRequest { id: note.id() })
        .await
        .unwrap();

        assert_eq!(answer.partner, Some(live));
        assert_eq!(answer.partner_draft, None);
    }

    #[tokio::test]
    async fn without_a_partner_the_draft_is_read_again_from_the_stored_xml() {
        let company_id = Uuid::now_v7();
        let note = supplier_note(company_id, None);
        let bytes = xml(
            &nfe_key(SUPPLIER_CNPJ, 7),
            SUPPLIER_CNPJ,
            COMPANY_CNPJ,
            "21960.00",
            1,
            "",
        );

        let answer = usecase(
            FakeInvoiceRepository::with(vec![note.clone()]).with_file(
                note.id(),
                FileKind::ReceivedXml,
                &bytes,
            ),
            FakePartnerDirectory::default(),
            FakeFinanceDirectory::default(),
        )
        .handle(&reader(company_id), PartnerDraftRequest { id: note.id() })
        .await
        .unwrap();

        let draft = answer.partner_draft.unwrap();
        assert_eq!(answer.partner, None);
        assert_eq!(draft.document, SUPPLIER_CNPJ);
        assert_eq!(draft.name.as_deref(), Some("Agropecuária São João Ltda"));
        assert_eq!(draft.types, ["supplier"]);
        assert_eq!(draft.state_registration.as_deref(), Some("9087654321"));
        assert_eq!(
            draft.address.and_then(|address| address.city),
            Some("Curitiba".to_string())
        );
    }

    #[tokio::test]
    async fn a_typed_note_gives_the_stored_name_document_and_types_only() {
        let company_id = Uuid::now_v7();
        let note = Invoice::received(company_id, received_data(1), None).unwrap();

        let answer = usecase(
            FakeInvoiceRepository::with(vec![note.clone()]),
            FakePartnerDirectory::default(),
            FakeFinanceDirectory::default(),
        )
        .handle(&reader(company_id), PartnerDraftRequest { id: note.id() })
        .await
        .unwrap();

        let draft = answer.partner_draft.unwrap();
        assert_eq!(draft.document, FARMER_CPF);
        assert_eq!(draft.name.as_deref(), Some("João da Silva"));
        assert_eq!(draft.types, ["producer"]);
        assert_eq!(draft.state_registration, None);
        assert_eq!(draft.address, None);
        assert_eq!(draft.phone, None);
    }

    #[tokio::test]
    async fn an_issued_note_is_invalid_and_reading_is_required() {
        let company_id = Uuid::now_v7();
        let issued = Invoice::issued(IssuedDraft {
            company_id,
            number: 7,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 100,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Homologation,
            tax_rule_id: Uuid::now_v7(),
            additional_info: None,
        })
        .unwrap();
        let usecase = usecase(
            FakeInvoiceRepository::with(vec![issued.clone()]),
            FakePartnerDirectory::default(),
            FakeFinanceDirectory::default(),
        );

        let answer = usecase
            .handle(&reader(company_id), PartnerDraftRequest { id: issued.id() })
            .await;
        let unallowed = usecase
            .handle(
                &member(company_id, &[]),
                PartnerDraftRequest { id: issued.id() },
            )
            .await;

        assert!(matches!(
            answer,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "id", ref message }))
                if message == ISSUED_BY_SYSTEM
        ));
        assert!(matches!(
            unallowed,
            Err(UseCaseError::Forbidden("invoice:read"))
        ));
    }

    #[tokio::test]
    async fn a_note_hidden_by_payroll_is_not_found() {
        let company_id = Uuid::now_v7();
        let title = OperationRef {
            kind: OperationKind::Title,
            id: Uuid::now_v7(),
            date: date("2026-10-01"),
            label: "Folha".to_string(),
        };
        let note = supplier_note(company_id, Some(InvoiceOperation::Title(title.id)));
        let build = || {
            usecase(
                FakeInvoiceRepository::with(vec![note.clone()]),
                FakePartnerDirectory::default(),
                FakeFinanceDirectory::default().with_candidate(
                    company_id,
                    Uuid::now_v7(),
                    1,
                    title.clone(),
                    true,
                ),
            )
        };

        let hidden = build()
            .handle(&reader(company_id), PartnerDraftRequest { id: note.id() })
            .await;
        let shown = build()
            .handle(
                &member(company_id, &["invoice:read", PAYROLL_READ]),
                PartnerDraftRequest { id: note.id() },
            )
            .await;

        assert!(matches!(hidden, Err(UseCaseError::NotFound("invoice"))));
        assert!(shown.is_ok());
    }
}
