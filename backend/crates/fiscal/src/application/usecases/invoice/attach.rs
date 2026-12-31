use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once, record_removed};
use shared_kernel::value_objects::{Document, capped_money};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::hand_restore::{
    AttachRefusal, NOT_AN_NFE, RestoreInput, RestoreSources, Restored, restore_removed, sha256,
};
use super::{PERSONAL_FIELDS, invoice_json, received_xml};
use crate::application::gateways::note_reader::NoteReader;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::invoice_repository::{InvoiceRepository, NewFile};
use crate::application::usecases::import::analysis::target;
use crate::application::usecases::import::{may_import, may_link_on_attach, read_note};
use crate::application::usecases::invalid;
use crate::enterprise::entities::invoice::{Invoice, ReceivedData};
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::import::signature_message;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceKind, InvoiceOperation, OperationKind,
};
use shared_kernel::storage::FileStorage;

pub use shared_kernel::nfe::MAX_XML_BYTES;
pub const MAX_PDF_BYTES: usize = 5 * 1024 * 1024;

#[derive(Clone, Default)]
pub struct TypedFields {
    pub kind: Option<String>,
    pub access_key: Option<String>,
    pub number: Option<String>,
    pub series: Option<String>,
    pub issuer_name: Option<String>,
    pub issuer_document: Option<String>,
    pub recipient_document: Option<String>,
    pub issued_on: Option<NaiveDate>,
    pub total: Option<i64>,
}

impl TypedFields {
    pub fn is_empty(&self) -> bool {
        self.kind.is_none()
            && self.access_key.is_none()
            && self.number.is_none()
            && self.series.is_none()
            && self.issuer_name.is_none()
            && self.issuer_document.is_none()
            && self.recipient_document.is_none()
            && self.issued_on.is_none()
            && self.total.is_none()
    }
}

#[derive(Default)]
pub struct AttachInvoiceRequest {
    pub xml: Option<Vec<u8>>,
    pub pdf: Option<Vec<u8>>,
    pub fields: TypedFields,
    pub operation: Option<String>,
    pub operation_id: Option<Uuid>,
    pub keep_unverified_signature: bool,
    pub retry: Option<RequestKey>,
}

impl AttachInvoiceRequest {
    /// The caller's attempt, with the fields and each file's SHA-256 in its hash: a multipart
    /// body never repeats byte by byte.
    fn attempt(&self, actor: &Actor) -> Result<Option<Attempt>, UseCaseError> {
        let Some(retry) = &self.retry else {
            return Ok(None);
        };
        let fields = &self.fields;
        let parts = json!({
            "request": retry.request_hash,
            "xml": self.xml.as_deref().map(sha256),
            "pdf": self.pdf.as_deref().map(sha256),
            "kind": fields.kind,
            "access_key": fields.access_key,
            "number": fields.number,
            "series": fields.series,
            "issuer_name": fields.issuer_name,
            "issuer_document": fields.issuer_document,
            "recipient_document": fields.recipient_document,
            "issued_on": fields.issued_on,
            "total": fields.total,
            "operation": self.operation,
            "operation_id": self.operation_id,
            "keep_unverified_signature": self.keep_unverified_signature,
        });
        Attempt::new(
            actor,
            RequestKey {
                key: retry.key,
                request_hash: sha256(parts.to_string().as_bytes()),
            },
        )
        .map(Some)
    }
}

pub struct AttachInvoiceResponse {
    pub data: Invoice,
    pub restored: bool,
    pub ignored: Vec<&'static str>,
    /// An earlier request with the same key saved it; this one saved nothing.
    pub replayed: bool,
    /// The note isn't as the caller sent it, and he doesn't read the notes: only its id is
    /// answered.
    pub hidden: bool,
}

/// What a caller without `invoice:read` sent: he is shown the note only while it is like this.
struct Sent {
    typed: Option<TypedFields>,
    operation: Option<(String, Uuid)>,
}

impl Sent {
    fn of(request: &AttachInvoiceRequest) -> Self {
        Self {
            typed: request.xml.is_none().then(|| request.fields.clone()),
            operation: request.operation.clone().zip(request.operation_id),
        }
    }

    fn matches(self, invoice: &Invoice) -> bool {
        let operation = invoice
            .operation()
            .map(|operation| (operation.kind().as_str().to_string(), operation.id()));
        let same_data = self.typed.is_none_or(|typed| {
            typed_data(typed)
                .ok()
                .and_then(|data| Invoice::received(invoice.company_id(), data, None).ok())
                .is_some_and(|typed| typed.received_data() == invoice.received_data())
        });
        operation == self.operation && same_data
    }
}

pub enum AttachOutcome {
    Saved(Box<AttachInvoiceResponse>),
    Refused(AttachRefusal),
}

pub struct AttachInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
    reader: Arc<dyn NoteReader>,
    companies: Arc<dyn CompanyDirectory>,
    file_storage: Arc<dyn FileStorage>,
}

fn is_key_reused(error: &UseCaseError) -> bool {
    matches!(
        error,
        UseCaseError::Domain(DomainError::Rule {
            code: "idempotency_key_reused",
            ..
        })
    )
}

fn mismatch(field: &'static str, label: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: format!("{label} não confere com o XML da nota."),
    }
}

fn check_same<T: PartialEq>(
    typed: Option<T>,
    read: &T,
    field: &'static str,
    label: &str,
) -> Result<(), DomainError> {
    match typed {
        Some(typed) if &typed != read => Err(mismatch(field, label)),
        _ => Ok(()),
    }
}

fn document(value: &str, field: &'static str) -> Result<Document, DomainError> {
    Document::new(value).map_err(|error| match error {
        DomainError::Invalid { message, .. } => DomainError::Invalid { field, message },
        other => other,
    })
}

fn kind(value: Option<&str>) -> Result<Option<InvoiceKind>, DomainError> {
    value
        .filter(|value| !value.is_empty())
        .map(str::parse::<InvoiceKind>)
        .transpose()
}

pub fn typed_data(fields: TypedFields) -> Result<ReceivedData, DomainError> {
    let required = |value: Option<String>, field: &'static str, message: &str| {
        value
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| DomainError::Invalid {
                field,
                message: message.to_string(),
            })
    };
    Ok(ReceivedData {
        kind: kind(fields.kind.as_deref())?.ok_or_else(|| DomainError::Invalid {
            field: "kind",
            message: "Escolha a espécie da nota.".to_string(),
        })?,
        access_key: fields
            .access_key
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .map(AccessKey::new)
            .transpose()?,
        number: required(fields.number, "number", "Informe o número da nota.")?,
        series: fields.series,
        issuer_name: required(
            fields.issuer_name,
            "issuer_name",
            "Informe o nome de quem emitiu a nota.",
        )?,
        issuer_document: document(
            &required(
                fields.issuer_document,
                "issuer_document",
                "Informe o CPF ou CNPJ de quem emitiu a nota.",
            )?,
            "issuer_document",
        )?,
        recipient_document: fields
            .recipient_document
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .map(|value| document(value, "recipient_document"))
            .transpose()?,
        issued_on: fields.issued_on.ok_or_else(|| DomainError::Invalid {
            field: "issued_on",
            message: "Informe uma data.".to_string(),
        })?,
        total: fields.total.ok_or_else(|| DomainError::Invalid {
            field: "total",
            message: "Informe o valor total.".to_string(),
        })?,
    })
}

fn from_xml(bytes: &[u8], fields: TypedFields) -> Result<ReceivedData, DomainError> {
    let read = received_xml::read(bytes)?;
    check_same(
        kind(fields.kind.as_deref())?,
        &read.kind,
        "kind",
        "A espécie",
    )?;
    if let Some(key) = fields
        .access_key
        .as_deref()
        .filter(|key| !key.trim().is_empty())
    {
        check_same(
            Some(AccessKey::new(key)?),
            read.access_key
                .as_ref()
                .ok_or_else(|| mismatch("access_key", "A chave de acesso"))?,
            "access_key",
            "A chave de acesso",
        )?;
    }
    check_same(fields.number, &read.number, "number", "O número")?;
    check_same(fields.series.map(Some), &read.series, "series", "A série")?;
    check_same(
        fields.issuer_name,
        &read.issuer_name,
        "issuer_name",
        "O nome de quem emitiu",
    )?;
    if let Some(value) = fields.issuer_document {
        check_same(
            Some(document(&value, "issuer_document")?),
            &read.issuer_document,
            "issuer_document",
            "O CPF ou CNPJ de quem emitiu",
        )?;
    }
    if let Some(value) = fields.recipient_document {
        check_same(
            Some(Some(document(&value, "recipient_document")?)),
            &read.recipient_document,
            "recipient_document",
            "O CPF ou CNPJ do destinatário",
        )?;
    }
    check_same(fields.issued_on, &read.issued_on, "issued_on", "A data")?;
    check_same(fields.total, &read.total, "total", "O valor total")?;
    Ok(read)
}

/// K-B / G-1: an integration key never keeps a new note whose signature is
/// not valid; `keep_unverified_signature` from a key is ignored.
async fn key_signature_refusal(
    reader: Arc<dyn NoteReader>,
    xml: Vec<u8>,
) -> Result<Option<AttachRefusal>, UseCaseError> {
    let reason = match read_note(reader, xml).await? {
        Ok((_, verdict)) if verdict.is_valid() => return Ok(None),
        Ok((_, verdict)) => verdict.code().to_string(),
        Err(_) => return Err(invalid("xml", NOT_AN_NFE)),
    };
    Ok(Some(AttachRefusal::SignatureNotVerified {
        message: signature_message(&reason).to_string(),
        reason,
    }))
}

async fn read_off_runtime(xml: Vec<u8>, fields: TypedFields) -> Result<ReceivedData, UseCaseError> {
    let read = tokio::task::spawn_blocking(move || from_xml(&xml, fields))
        .await
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
    Ok(read?)
}

pub async fn checked_operation(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    operation: Option<&str>,
    operation_id: Option<Uuid>,
) -> Result<Option<InvoiceOperation>, UseCaseError> {
    let kind = operation
        .filter(|value| !value.is_empty())
        .map(str::parse::<OperationKind>)
        .transpose()?;
    let (kind, id) = match (kind, operation_id) {
        (None, None) => return Ok(None),
        (Some(kind), Some(id)) => (kind, id),
        (None, Some(_)) => {
            return Err(invalid(
                "operation",
                "Escolha a que a nota se refere, ou deixe sem vínculo.",
            ));
        }
        (Some(_), None) => {
            return Err(invalid(
                "operation_id",
                "Escolha a que a nota se refere, ou deixe sem vínculo.",
            ));
        }
    };
    if !finance
        .operation_ids(company_id, kind, &[id])
        .await?
        .contains(&id)
    {
        return Err(UseCaseError::NotFound(kind.entity()));
    }
    Ok(Some(InvoiceOperation::new(kind, id)))
}

impl AttachInvoiceUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        finance: Arc<dyn FinanceDirectory>,
        reader: Arc<dyn NoteReader>,
        companies: Arc<dyn CompanyDirectory>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            invoice_repository,
            finance,
            reader,
            companies,
            file_storage,
        }
    }

    #[cfg(test)]
    pub async fn handle(
        &self,
        actor: &Actor,
        request: AttachInvoiceRequest,
    ) -> Result<AttachInvoiceResponse, UseCaseError> {
        match self.attach(actor, request).await? {
            AttachOutcome::Saved(response) => Ok(*response),
            AttachOutcome::Refused(refusal) => Err(refusal.into_error()),
        }
    }

    pub async fn attach(
        &self,
        actor: &Actor,
        request: AttachInvoiceRequest,
    ) -> Result<AttachOutcome, UseCaseError> {
        may_import(actor)?;
        if !may_link_on_attach(actor)
            && (request
                .operation
                .as_deref()
                .is_some_and(|value| !value.is_empty())
                || request.operation_id.is_some())
        {
            return Ok(AttachOutcome::Refused(AttachRefusal::LinkNotAllowed));
        }
        let attempt = request.attempt(actor)?;
        let seen = (!actor.has("invoice:read")).then(|| Sent::of(&request));
        let mut refusal = None;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.invoice_repository.saved_by(attempt),
            async {
                match self.save(actor, request, attempt.as_ref()).await? {
                    AttachOutcome::Saved(response) => Ok(response),
                    AttachOutcome::Refused(refused) => {
                        refusal = Some(refused.clone());
                        Err(refused.into_error())
                    }
                }
            },
        )
        .await;
        match outcome {
            Ok(Outcome::Saved(mut response)) => {
                response.hidden =
                    response.restored && seen.is_some_and(|sent| !sent.matches(&response.data));
                if response.hidden {
                    response.ignored.retain(|part| *part == "fields");
                }
                Ok(AttachOutcome::Saved(response))
            }
            Ok(Outcome::Replayed(id)) => {
                let data = self
                    .invoice_repository
                    .find_by_id(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                let hidden = seen.is_some_and(|sent| !sent.matches(&data));
                Ok(AttachOutcome::Saved(Box::new(AttachInvoiceResponse {
                    data,
                    restored: false,
                    ignored: Vec::new(),
                    replayed: true,
                    hidden,
                })))
            }
            Err(error) => match refusal {
                Some(refused) if !is_key_reused(&error) => Ok(AttachOutcome::Refused(refused)),
                _ => Err(error),
            },
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: AttachInvoiceRequest,
        attempt: Option<&Attempt>,
    ) -> Result<AttachOutcome, UseCaseError> {
        let fields_sent = !request.fields.is_empty();
        let xml_sent = request.xml.clone();
        let pdf_sent = request.pdf.clone();

        let mut files = Vec::new();
        if let Some(xml) = &request.xml {
            if xml.len() > MAX_XML_BYTES {
                return Err(invalid(
                    "xml",
                    "O XML passa de 1 MB. Escolha um arquivo menor.",
                ));
            }
            files.push(NewFile {
                kind: FileKind::ReceivedXml,
                bytes: xml.clone(),
            });
        }
        if let Some(pdf) = request.pdf {
            if pdf.len() > MAX_PDF_BYTES {
                return Err(invalid(
                    "pdf",
                    "O PDF passa de 5 MB. Escolha um arquivo menor.",
                ));
            }
            if !pdf.starts_with(b"%PDF-") {
                return Err(invalid("pdf", "Use o arquivo PDF da nota, com final .pdf."));
            }
            files.push(NewFile {
                kind: FileKind::ReceivedPdf,
                bytes: pdf,
            });
        }
        let data = match &request.xml {
            Some(xml) => read_off_runtime(xml.clone(), request.fields).await?,
            None if files.is_empty() => {
                return Err(invalid("xml", "Envie o XML, o PDF ou os dois."));
            }
            None => {
                request
                    .fields
                    .total
                    .map(|total| capped_money("total", total))
                    .transpose()?;
                typed_data(request.fields)?
            }
        };
        let operation = checked_operation(
            self.finance.as_ref(),
            actor.company_id(),
            request.operation.as_deref(),
            request.operation_id,
        )
        .await?;
        if let Some(key) = data.access_key.clone() {
            let notes = self
                .invoice_repository
                .notes_by_keys(actor.company_id(), std::slice::from_ref(&key))
                .await?;
            if let Some(note) = target(&notes).filter(|note| {
                note.is_removed()
                    && note.direction
                        == crate::enterprise::value_objects::invoice::InvoiceDirection::Received
            }) {
                let company_documents = self
                    .companies
                    .documents(&[actor.company_id()])
                    .await?
                    .remove(&actor.company_id())
                    .into_iter()
                    .collect();
                let sources = RestoreSources {
                    invoices: self.invoice_repository.as_ref(),
                    finance: self.finance.clone(),
                    reader: self.reader.clone(),
                    storage: self.file_storage.as_ref(),
                    company_documents,
                };
                let input = RestoreInput {
                    xml: xml_sent,
                    pdf: pdf_sent,
                    fields_sent,
                    keep_unverified_signature: request.keep_unverified_signature
                        && actor.user_id().is_some(),
                    link: operation,
                };
                return Ok(
                    match restore_removed(&sources, actor, note, input, attempt).await? {
                        Restored::Done { data, ignored } => {
                            AttachOutcome::Saved(Box::new(AttachInvoiceResponse {
                                data: *data,
                                restored: true,
                                ignored,
                                replayed: false,
                                hidden: false,
                            }))
                        }
                        Restored::Refused(refusal) => AttachOutcome::Refused(refusal),
                    },
                );
            }
        }
        if actor.user_id().is_none()
            && let Some(xml) = xml_sent
            && let Some(refusal) = key_signature_refusal(self.reader.clone(), xml).await?
        {
            return Ok(AttachOutcome::Refused(refusal));
        }
        let invoice = Invoice::received(actor.company_id(), data, operation)?;

        let action = ActionPerformed::new(actor, "fiscal.invoice.attach", "invoice", invoice.id())
            .after(invoice_json(&invoice))
            .personal_fields(PERSONAL_FIELDS);
        self.invoice_repository
            .register_received(&invoice, &files, &action, attempt)
            .await?;

        Ok(AttachOutcome::Saved(Box::new(AttachInvoiceResponse {
            data: invoice,
            restored: false,
            ignored: Vec::new(),
            replayed: false,
            hidden: false,
        })))
    }
}

#[cfg(test)]
mod tests {

    use shared_kernel::idempotency::Stored;

    use super::*;
    use crate::application::gateways::fakes::note_reader::FakeNoteReader;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{FARMER_CPF, access_key, date, member};
    use crate::application::usecases::invoice::received_xml::tests::nfe_xml;

    struct Setup {
        company_id: Uuid,
        purchase_id: Uuid,
        invoices: Arc<FakeInvoiceRepository>,
        usecase: AttachInvoiceUseCase,
    }

    fn setup() -> Setup {
        let company_id = Uuid::now_v7();
        let purchase_id = Uuid::now_v7();
        let invoices = Arc::new(FakeInvoiceRepository::default());
        Setup {
            company_id,
            purchase_id,
            invoices: invoices.clone(),
            usecase: AttachInvoiceUseCase::new(
                invoices,
                Arc::new(FakeFinanceDirectory::default().with_operation(
                    company_id,
                    OperationKind::Purchase,
                    purchase_id,
                )),
                Arc::new(FakeNoteReader::default()),
                Arc::new(FakeCompanyDirectory::default()),
                Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
            ),
        }
    }

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["invoice:create"])
    }

    fn typed() -> TypedFields {
        TypedFields {
            kind: Some("other".to_string()),
            number: Some("55".to_string()),
            issuer_name: Some("Ana Souza".to_string()),
            issuer_document: Some(FARMER_CPF.to_string()),
            issued_on: Some(date("2026-10-02")),
            total: Some(10_000),
            ..TypedFields::default()
        }
    }

    #[tokio::test]
    async fn with_the_xml_the_fields_come_from_it_and_the_link_is_checked() {
        let setup = setup();
        let key = access_key(3);

        let invoice = setup
            .usecase
            .handle(
                &actor(setup.company_id),
                AttachInvoiceRequest {
                    xml: Some(nfe_xml(key.as_str()).into_bytes()),
                    pdf: Some(b"%PDF-1.7 danfe".to_vec()),
                    operation: Some("purchase".to_string()),
                    operation_id: Some(setup.purchase_id),
                    ..AttachInvoiceRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(invoice.number(), "1234");
        assert_eq!(invoice.access_key(), Some(&key));
        assert!(invoice.is_received());
        assert_eq!(
            invoice.operation(),
            Some(InvoiceOperation::Purchase(setup.purchase_id))
        );
        assert_eq!(
            setup.invoices.file_kinds(invoice.id()),
            [FileKind::ReceivedPdf, FileKind::ReceivedXml]
        );
        let action = &setup.invoices.actions()[0];
        assert_eq!(action.action, "fiscal.invoice.attach");
        assert!(
            action
                .personal_fields
                .contains(&"/issuer_document".to_string())
        );
    }

    #[tokio::test]
    async fn fields_sent_with_the_xml_must_match_it() {
        let setup = setup();
        let key = access_key(4);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &actor(setup.company_id),
                    AttachInvoiceRequest {
                        xml: Some(nfe_xml(key.as_str()).into_bytes()),
                        fields: TypedFields {
                            total: Some(1),
                            ..TypedFields::default()
                        },
                        ..AttachInvoiceRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "total",
                ..
            }))
        ));
        assert!(
            setup
                .usecase
                .handle(
                    &actor(setup.company_id),
                    AttachInvoiceRequest {
                        xml: Some(nfe_xml(key.as_str()).into_bytes()),
                        fields: TypedFields {
                            number: Some("1234".to_string()),
                            kind: Some("nfe".to_string()),
                            ..TypedFields::default()
                        },
                        ..AttachInvoiceRequest::default()
                    },
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn with_only_a_pdf_the_user_types_the_fields() {
        let setup = setup();

        let invoice = setup
            .usecase
            .handle(
                &actor(setup.company_id),
                AttachInvoiceRequest {
                    pdf: Some(b"%PDF-1.4".to_vec()),
                    fields: typed(),
                    ..AttachInvoiceRequest::default()
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(invoice.kind(), InvoiceKind::Other);
        assert!(invoice.access_key().is_none());
        assert_eq!(invoice.total(), 10_000);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &actor(setup.company_id),
                    AttachInvoiceRequest {
                        pdf: Some(b"%PDF-1.4".to_vec()),
                        fields: TypedFields {
                            kind: Some("nfe".to_string()),
                            ..typed()
                        },
                        ..AttachInvoiceRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "access_key",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_typed_total_takes_up_to_one_hundred_billion_reais() {
        let setup = setup();
        let cap = shared_kernel::value_objects::MONEY_CAP_CENTS;
        let attach = |total: i64| AttachInvoiceRequest {
            pdf: Some(b"%PDF-1.4".to_vec()),
            fields: TypedFields {
                total: Some(total),
                ..typed()
            },
            ..AttachInvoiceRequest::default()
        };

        let above = setup
            .usecase
            .handle(&actor(setup.company_id), attach(cap + 1))
            .await;
        let invoice = setup
            .usecase
            .handle(&actor(setup.company_id), attach(cap))
            .await
            .unwrap()
            .data;

        assert!(matches!(
            above,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "total",
                ..
            }))
        ));
        assert_eq!(invoice.total(), cap);
    }

    #[tokio::test]
    async fn needs_a_file_within_its_size_and_a_real_pdf() {
        let setup = setup();
        for (request, field) in [
            (AttachInvoiceRequest::default(), "xml"),
            (
                AttachInvoiceRequest {
                    xml: Some(vec![b' '; MAX_XML_BYTES + 1]),
                    ..AttachInvoiceRequest::default()
                },
                "xml",
            ),
            (
                AttachInvoiceRequest {
                    pdf: Some(b"not a pdf".to_vec()),
                    fields: typed(),
                    ..AttachInvoiceRequest::default()
                },
                "pdf",
            ),
            (
                AttachInvoiceRequest {
                    xml: Some(b"<html/>".to_vec()),
                    ..AttachInvoiceRequest::default()
                },
                "xml",
            ),
        ] {
            match setup
                .usecase
                .handle(&actor(setup.company_id), request)
                .await
            {
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) => {
                    assert_eq!(got, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn a_refusal_whose_key_another_request_took_meanwhile_answers_the_reused_key() {
        let setup = setup();
        let integration = Actor::integration(
            None,
            Uuid::now_v7(),
            setup.company_id,
            ["invoice:create".to_string()].into(),
        );
        let unverified = || AttachInvoiceRequest {
            xml: Some(nfe_xml(access_key(6).as_str()).into_bytes()),
            retry: Some(RequestKey {
                key: Uuid::now_v7(),
                request_hash: "a".repeat(64),
            }),
            ..AttachInvoiceRequest::default()
        };

        let refused = setup.usecase.attach(&integration, unverified()).await;
        setup.invoices.save_key_meanwhile(Stored {
            request_hash: "b".repeat(64),
            record_id: Uuid::now_v7(),
        });
        let reused = setup.usecase.attach(&integration, unverified()).await;

        assert!(matches!(
            refused,
            Ok(AttachOutcome::Refused(
                AttachRefusal::SignatureNotVerified { .. }
            ))
        ));
        assert!(reused.is_err_and(|error| is_key_reused(&error)));
    }

    #[tokio::test]
    async fn the_same_access_key_twice_is_a_conflict() {
        let setup = setup();
        let xml = nfe_xml(access_key(5).as_str()).into_bytes();
        let request = || AttachInvoiceRequest {
            xml: Some(xml.clone()),
            ..AttachInvoiceRequest::default()
        };

        setup
            .usecase
            .handle(&actor(setup.company_id), request())
            .await
            .unwrap();

        assert!(matches!(
            setup
                .usecase
                .handle(&actor(setup.company_id), request())
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }

    #[tokio::test]
    async fn a_link_to_an_operation_that_does_not_exist_is_not_found() {
        let setup = setup();

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &actor(setup.company_id),
                    AttachInvoiceRequest {
                        pdf: Some(b"%PDF-1.4".to_vec()),
                        fields: typed(),
                        operation: Some("freight".to_string()),
                        operation_id: Some(setup.purchase_id),
                        ..AttachInvoiceRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::NotFound("freight"))
        ));
        assert!(matches!(
            setup
                .usecase
                .handle(
                    &actor(setup.company_id),
                    AttachInvoiceRequest {
                        pdf: Some(b"%PDF-1.4".to_vec()),
                        fields: typed(),
                        operation_id: Some(setup.purchase_id),
                        ..AttachInvoiceRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "operation",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_invoice_create() {
        let setup = setup();

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &member(setup.company_id, &["invoice:read"]),
                    AttachInvoiceRequest {
                        pdf: Some(b"%PDF-1.4".to_vec()),
                        fields: typed(),
                        ..AttachInvoiceRequest::default()
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:create"))
        ));
    }

    #[tokio::test]
    async fn an_import_only_caller_attaches_without_a_link_and_is_refused_one_before_storing() {
        let setup = setup();
        let importer = member(setup.company_id, &["invoice_import:create"]);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            setup.company_id,
            ["invoice_import:create".to_string()].into_iter().collect(),
        );

        for caller in [&importer, &key] {
            let linked = setup
                .usecase
                .attach(
                    caller,
                    AttachInvoiceRequest {
                        pdf: Some(b"%PDF-1.4".to_vec()),
                        fields: typed(),
                        operation: Some("purchase".to_string()),
                        operation_id: Some(setup.purchase_id),
                        ..AttachInvoiceRequest::default()
                    },
                )
                .await
                .unwrap();
            assert!(matches!(
                linked,
                AttachOutcome::Refused(AttachRefusal::LinkNotAllowed)
            ));
        }
        assert!(setup.invoices.all().is_empty());
        assert!(setup.invoices.actions().is_empty());

        let kept = setup
            .usecase
            .handle(
                &importer,
                AttachInvoiceRequest {
                    pdf: Some(b"%PDF-1.4".to_vec()),
                    fields: typed(),
                    ..AttachInvoiceRequest::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(kept.data.operation(), None);
        assert!(!kept.restored);
    }
}
