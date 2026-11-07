use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::nfe_gateway::NfeGateway;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::invoice_repository::{FileInfo, InvoiceRepository};
use crate::application::usecases::invoice::file_content::{FileBytes, file_bytes};
use crate::application::usecases::invoice::payroll::ensure_visible;
use crate::enterprise::value_objects::invoice::FileKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadFormat {
    Xml,
    Pdf,
}

pub struct DownloadInvoiceRequest {
    pub id: Uuid,
    pub format: DownloadFormat,
}

pub struct DownloadInvoiceResponse {
    pub data: FileBytes,
    pub file_name: String,
}

pub struct DownloadInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    gateway: Arc<dyn NfeGateway>,
    file_storage: Arc<dyn FileStorage>,
    finance: Arc<dyn FinanceDirectory>,
}

impl DownloadInvoiceUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        gateway: Arc<dyn NfeGateway>,
        file_storage: Arc<dyn FileStorage>,
        finance: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            invoice_repository,
            gateway,
            file_storage,
            finance,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DownloadInvoiceRequest,
    ) -> Result<DownloadInvoiceResponse, UseCaseError> {
        actor.require("invoice:read")?;

        let invoice = self
            .invoice_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        ensure_visible(self.finance.as_ref(), actor, &invoice).await?;
        let kind = match (invoice.is_received(), request.format) {
            (true, DownloadFormat::Xml) => FileKind::ReceivedXml,
            (true, DownloadFormat::Pdf) => FileKind::ReceivedPdf,
            (false, DownloadFormat::Xml) => FileKind::AuthorizedXml,
            (false, DownloadFormat::Pdf) => FileKind::Danfe,
        };
        let stem = invoice
            .access_key()
            .map(|key| key.as_str().to_string())
            .unwrap_or_else(|| invoice.id().to_string());
        let extension = match request.format {
            DownloadFormat::Xml => "xml",
            DownloadFormat::Pdf => "pdf",
        };

        let stored = self
            .invoice_repository
            .file(actor.company_id(), invoice.id(), kind)
            .await?;
        let file = match (stored, kind) {
            (Some(file), _) => file_bytes(self.file_storage.as_ref(), invoice.id(), file).await?,
            (None, FileKind::Danfe) => {
                let authorized = self
                    .invoice_repository
                    .file(actor.company_id(), invoice.id(), FileKind::AuthorizedXml)
                    .await?
                    .ok_or(UseCaseError::NotFound("file"))?;
                let authorized =
                    file_bytes(self.file_storage.as_ref(), invoice.id(), authorized).await?;
                let xml = String::from_utf8_lossy(&authorized.bytes);
                let pdf = self.gateway.danfe(&xml).await?;
                FileBytes {
                    info: FileInfo {
                        kind,
                        content_type: kind.content_type().to_string(),
                        size: pdf.len() as i64,
                        sha256: String::new(),
                    },
                    bytes: pdf,
                }
            }
            (None, _) => return Err(UseCaseError::NotFound("file")),
        };

        Ok(DownloadInvoiceResponse {
            data: file,
            file_name: format!("{stem}.{extension}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::nfe_gateway::{Call, FakeNfeGateway};
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{member, received};
    use shared_kernel::storage::InMemoryFileStorage;

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["invoice:read"])
    }

    #[tokio::test]
    async fn gives_the_received_files_named_after_the_access_key() {
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let usecase = DownloadInvoiceUseCase::new(
            Arc::new(
                FakeInvoiceRepository::with(vec![invoice.clone()]).with_file(
                    invoice.id(),
                    FileKind::ReceivedXml,
                    b"<nfeProc/>",
                ),
            ),
            Arc::new(FakeNfeGateway::default()),
            Arc::new(InMemoryFileStorage::default()),
            Arc::new(FakeFinanceDirectory::default()),
        );

        let response = usecase
            .handle(
                &actor(company_id),
                DownloadInvoiceRequest {
                    id: invoice.id(),
                    format: DownloadFormat::Xml,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.bytes, b"<nfeProc/>");
        assert_eq!(response.data.info.content_type, "application/xml");
        assert_eq!(
            response.file_name,
            format!("{}.xml", invoice.access_key().unwrap().as_str())
        );
        assert!(matches!(
            usecase
                .handle(
                    &actor(company_id),
                    DownloadInvoiceRequest {
                        id: invoice.id(),
                        format: DownloadFormat::Pdf,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("file"))
        ));
    }

    #[tokio::test]
    async fn a_received_file_kept_in_the_bucket_is_served_after_its_digest_is_checked() {
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let key = format!("fiscal/{company_id}/{}", Uuid::now_v7());
        let usecase = DownloadInvoiceUseCase::new(
            Arc::new(
                FakeInvoiceRepository::with(vec![invoice.clone()]).with_stored_file(
                    invoice.id(),
                    FileKind::ReceivedPdf,
                    &key,
                    b"%PDF-1.7",
                ),
            ),
            Arc::new(FakeNfeGateway::default()),
            Arc::new(InMemoryFileStorage::with(&key, b"%PDF-1.7")),
            Arc::new(FakeFinanceDirectory::default()),
        );

        let response = usecase
            .handle(
                &actor(company_id),
                DownloadInvoiceRequest {
                    id: invoice.id(),
                    format: DownloadFormat::Pdf,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.bytes, b"%PDF-1.7");
        assert_eq!(response.data.info.content_type, "application/pdf");
    }

    #[tokio::test]
    async fn a_missing_danfe_of_an_authorized_note_is_rendered_from_its_xml() {
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let issued = crate::enterprise::entities::invoice::Invoice::issued(
            crate::enterprise::entities::invoice::IssuedDraft {
                company_id,
                number: 9,
                series: 1,
                issuer_document: invoice.issuer_document().clone(),
                issuer_name: "Boa Safra".to_string(),
                recipient_document: invoice.issuer_document().clone(),
                issued_on: invoice.issued_on(),
                total: 1,
                sale_id: Uuid::now_v7(),
                environment:
                    crate::enterprise::value_objects::nfe_environment::NfeEnvironment::Homologation,
                tax_rule_id: Uuid::now_v7(),
                additional_info: None,
            },
        )
        .unwrap();
        let gateway = Arc::new(FakeNfeGateway::default());
        let usecase = DownloadInvoiceUseCase::new(
            Arc::new(FakeInvoiceRepository::with(vec![issued.clone()]).with_file(
                issued.id(),
                FileKind::AuthorizedXml,
                b"<nfeProc/>",
            )),
            gateway.clone(),
            Arc::new(InMemoryFileStorage::default()),
            Arc::new(FakeFinanceDirectory::default()),
        );

        let response = usecase
            .handle(
                &actor(company_id),
                DownloadInvoiceRequest {
                    id: issued.id(),
                    format: DownloadFormat::Pdf,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.bytes, b"%PDF-danfe");
        assert_eq!(gateway.calls(), [Call::Danfe]);
        assert_eq!(response.file_name, format!("{}.pdf", issued.id()));
    }

    #[tokio::test]
    async fn another_companys_note_is_not_found_and_reading_is_required() {
        let invoice = received(Uuid::now_v7(), None);
        let usecase = DownloadInvoiceUseCase::new(
            Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()])),
            Arc::new(FakeNfeGateway::default()),
            Arc::new(InMemoryFileStorage::default()),
            Arc::new(FakeFinanceDirectory::default()),
        );
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase
                .handle(
                    &actor(company_id),
                    DownloadInvoiceRequest {
                        id: invoice.id(),
                        format: DownloadFormat::Xml
                    }
                )
                .await,
            Err(UseCaseError::NotFound("invoice"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &[]),
                    DownloadInvoiceRequest {
                        id: invoice.id(),
                        format: DownloadFormat::Xml
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:read"))
        ));
    }
}
