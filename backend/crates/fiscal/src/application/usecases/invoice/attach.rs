use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{Document, capped_money};
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, invoice_json, received_xml};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::invoice_repository::{InvoiceRepository, NewFile};
use crate::application::usecases::invalid;
use crate::enterprise::entities::invoice::{Invoice, ReceivedData};
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceKind, InvoiceOperation, OperationKind,
};

pub const MAX_XML_BYTES: usize = 1024 * 1024;
pub const MAX_PDF_BYTES: usize = 5 * 1024 * 1024;

#[derive(Default)]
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
}

pub struct AttachInvoiceResponse {
    pub data: Invoice,
}

pub struct AttachInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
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
    ) -> Self {
        Self {
            invoice_repository,
            finance,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AttachInvoiceRequest,
    ) -> Result<AttachInvoiceResponse, UseCaseError> {
        actor.require("invoice:create")?;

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
        let invoice = Invoice::received(actor.company_id(), data, operation)?;

        let action = ActionPerformed::new(actor, "fiscal.invoice.attach", "invoice", invoice.id())
            .after(invoice_json(&invoice))
            .personal_fields(PERSONAL_FIELDS);
        self.invoice_repository
            .register_received(&invoice, &files, &action)
            .await?;

        Ok(AttachInvoiceResponse { data: invoice })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
