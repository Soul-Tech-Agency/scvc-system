//! `POST /documents/xml-preview`: reads and verifies an NF-e XML through the shared verifier and
//! stores nothing (ADR 0016 API sketch, Amendment 4: the real verdict).
use sha2::{Digest, Sha256};
use shared_kernel::storage::ByteStream;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::upload::incoming;
use super::{
    Documents, DuplicateAnswer, ReadInvoice, document_seen, duplicate_report, may_attach,
    read_invoice, visibility,
};
use crate::application::repositories::traits::document_repository::DuplicateQuery;
use crate::application::usecases::invalid;
use crate::enterprise::entities::document::{Satellite, file_name};
use crate::enterprise::value_objects::doc_type::TargetKind;
use crate::enterprise::value_objects::document_media::DocumentMedia;

pub struct XmlPreview {
    /// The fields as they would be stored (read from the XML, locked).
    pub satellite: Satellite,
    /// The real verdict: `valid`, `valid_legacy_chain`, `valid_unchained`, `invalid`, `absent`.
    pub signature: &'static str,
    /// The AC-35 text of a signature that is not verified; `None` when verified.
    pub signature_text: Option<&'static str>,
    pub fiscal_invoice_id: Option<Uuid>,
    /// The finance nota fiscal holding the key, when the caller may see it.
    pub existing_document: Option<(Uuid, String)>,
    pub duplicates: Vec<DuplicateAnswer>,
    pub restricted_count: usize,
}

pub struct XmlPreviewUseCase {
    documents: Documents,
}

impl XmlPreviewUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    /// Before the body: anyone who may attach to some target.
    pub fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
        if may_attach(actor, TargetKind::Title) || may_attach(actor, TargetKind::Settlement) {
            Ok(())
        } else {
            Err(UseCaseError::Forbidden("settlement:create"))
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        body: ByteStream,
    ) -> Result<XmlPreview, UseCaseError> {
        Self::authorize(actor)?;
        let company_id = actor.company_id();
        let incoming = incoming(body).await?;
        if incoming.media != DocumentMedia::Xml {
            return Err(invalid("file", "Este XML não é de uma NF-e."));
        }
        let bytes = incoming.whole().await?;
        let ReadInvoice {
            satellite,
            signature_text,
        } = read_invoice(&self.documents, &bytes).await?;
        let invoice = satellite
            .invoice()
            .ok_or_else(|| invalid("file", "Este XML não é de uma NF-e."))?;
        let signature = invoice.signature.map_or("absent", |status| status.as_str());
        let key = invoice
            .access_key
            .as_ref()
            .map(|key| key.as_str().to_string())
            .ok_or_else(|| invalid("file", "Este XML não é de uma NF-e."))?;
        let visibility = visibility(actor);
        let hidden_partners = self.documents.hidden_partners(actor).await?;
        let repository = &self.documents.repositories.documents;
        let fiscal_invoice_id = match self
            .documents
            .document_ports
            .fiscal_notes
            .by_access_key(company_id, &key)
            .await?
        {
            Some(note) => Some(note.invoice_id),
            None => repository.fiscal_note_by_key(company_id, &key).await?,
        };
        let existing_document = match repository
            .by_access_key(company_id, &key, &hidden_partners)
            .await?
        {
            Some(holder) if !holder.restricted || visibility.payroll => repository
                .views(company_id, &[holder.document_id], &hidden_partners)
                .await?
                .into_iter()
                .find(|view| document_seen(visibility, view))
                .map(|view| {
                    (
                        view.document.id(),
                        file_name(&view.document, view.satellite.as_ref(), &view.current),
                    )
                }),
            _ => None,
        };
        let matches = repository
            .duplicates(
                company_id,
                &DuplicateQuery {
                    sha256: Some(hex::encode(Sha256::digest(&bytes))),
                    access_key: None,
                    transaction_id: None,
                    except: None,
                },
            )
            .await?;
        let (duplicates, restricted_count) = duplicate_report(
            &self.documents,
            company_id,
            visibility,
            &hidden_partners,
            &matches,
        )
        .await?;
        Ok(XmlPreview {
            signature,
            signature_text,
            satellite,
            fiscal_invoice_id,
            existing_document,
            duplicates,
            restricted_count,
        })
    }
}
