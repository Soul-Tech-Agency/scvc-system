use serde_json::json;
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::Attempt;
use shared_kernel::nfe::{NfeData, SignatureVerdict};
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::file_content::file_bytes;
use super::update::{FinanceTitleGuard, has_purchase};
use crate::application::gateways::note_reader::NoteReader;
use crate::application::ports::finance_directory::{FinanceDirectory, PurchaseRef};
use crate::application::repositories::traits::import_repository::{
    FilePlace, KeyedNote, NoteFile, NoteOutcome, NoteWrite, XmlChange,
};
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::import::analysis::check_file;
use crate::application::usecases::import::confirm::{duplicatas_of, received_from, xml_details};
use crate::application::usecases::import::read_note;
use crate::application::usecases::invalid;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::import::signature_message;
use crate::enterprise::value_objects::invoice::{FileKind, InvoiceOperation};

pub const CONFLICTING_CONTENT: &str =
    "Conteúdo diferente da nota removida com esta chave. A nota não foi restaurada.";
pub const REMOVED_NEEDS_MEMBER: &str =
    "Esta nota foi removida. Restaure pela tela, com seu usuário.";
pub const LINK_NOT_ALLOWED: &str = "Quem só pode importar notas não pode ligá-las a uma operação. Envie a nota sem a operação; a ligação é feita depois, na tela da nota, por quem pode ligar notas.";
pub const NOT_AN_NFE: &str = "Este arquivo não é um XML de NF-e desta empresa.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachRefusal {
    SignatureNotVerified { reason: String, message: String },
    ConflictingContent,
    RemovedNoteNeedsMember,
    LinkNotAllowed,
}

impl AttachRefusal {
    pub fn into_error(self) -> UseCaseError {
        match self {
            AttachRefusal::SignatureNotVerified { message, .. } => {
                UseCaseError::Domain(DomainError::Rule {
                    code: "signature_not_verified",
                    message,
                })
            }
            AttachRefusal::ConflictingContent => UseCaseError::Conflict {
                code: "conflicting_content",
                message: CONFLICTING_CONTENT.to_string(),
            },
            AttachRefusal::RemovedNoteNeedsMember => UseCaseError::Conflict {
                code: "removed_note_needs_member",
                message: REMOVED_NEEDS_MEMBER.to_string(),
            },
            AttachRefusal::LinkNotAllowed => UseCaseError::Forbidden("invoice:create"),
        }
    }
}

pub struct RestoreSources<'a> {
    pub invoices: &'a dyn InvoiceRepository,
    pub finance: std::sync::Arc<dyn FinanceDirectory>,
    pub reader: std::sync::Arc<dyn NoteReader>,
    pub storage: &'a dyn FileStorage,
    pub company_documents: Vec<Document>,
}

pub struct RestoreInput {
    pub xml: Option<Vec<u8>>,
    pub pdf: Option<Vec<u8>>,
    pub fields_sent: bool,
    pub keep_unverified_signature: bool,
    pub link: Option<InvoiceOperation>,
}

pub enum Restored {
    Done {
        data: Box<Invoice>,
        ignored: Vec<&'static str>,
    },
    Refused(AttachRefusal),
}

pub(super) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn inline(kind: FileKind, bytes: Vec<u8>) -> NoteFile {
    NoteFile {
        kind,
        size: bytes.len() as i64,
        sha256: sha256(&bytes),
        place: FilePlace::Inline(bytes),
        original_name: None,
    }
}

fn digest_of(read: Result<(NfeData, SignatureVerdict), DomainError>) -> Option<String> {
    let (data, _) = read.ok()?;
    data.content_digest
        .map(|digest| digest.as_str().to_string())
}

async fn stored_digest(
    sources: &RestoreSources<'_>,
    company_id: Uuid,
    note: &KeyedNote,
) -> Result<Option<String>, UseCaseError> {
    if note.signed_digest.is_some() {
        return Ok(note.signed_digest.clone());
    }
    let Some(file) = sources
        .invoices
        .file(company_id, note.invoice_id, FileKind::ReceivedXml)
        .await?
    else {
        return Ok(None);
    };
    let bytes = file_bytes(sources.storage, note.invoice_id, file).await?;
    Ok(digest_of(
        read_note(sources.reader.clone(), bytes.bytes).await?,
    ))
}

/// The purchase a removed note comes back linked to: the one opened from it, or the one it had
/// when it was removed, while that one isn't canceled (#154, AC-47).
pub async fn kept_purchase(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    note: &KeyedNote,
) -> Result<Option<Uuid>, UseCaseError> {
    Ok(finance
        .purchase_of_note(company_id, note.invoice_id, note.purchase_id)
        .await?
        .filter(PurchaseRef::holds_its_note)
        .map(|purchase| purchase.id))
}

pub async fn restore_removed(
    sources: &RestoreSources<'_>,
    actor: &Actor,
    note: &KeyedNote,
    input: RestoreInput,
    attempt: Option<&Attempt>,
) -> Result<Restored, UseCaseError> {
    if actor.user_id().is_none() {
        return Ok(Restored::Refused(AttachRefusal::RemovedNoteNeedsMember));
    }
    let company_id = actor.company_id();
    let mut ignored = Vec::new();
    if input.fields_sent {
        ignored.push("fields");
    }
    let mut added = Vec::new();
    let mut xml_change = None;
    let mut signature = None;
    if let Some(bytes) = input.xml {
        let read = read_note(sources.reader.clone(), bytes.clone()).await?;
        if note.xml_sha256.is_some() {
            let old = stored_digest(sources, company_id, note).await?;
            let same = match (old, digest_of(read)) {
                (Some(old), Some(new)) => old == new,
                _ => note.xml_sha256.as_deref() == Some(sha256(&bytes).as_str()),
            };
            if !same {
                return Ok(Restored::Refused(AttachRefusal::ConflictingContent));
            }
            ignored.push("xml");
        } else {
            let read = check_file(read, &sources.company_documents)
                .map_err(|_| invalid("xml", NOT_AN_NFE))?;
            let verified = read.verdict.is_valid();
            if !verified && !input.keep_unverified_signature {
                let reason = read.verdict.code().to_string();
                return Ok(Restored::Refused(AttachRefusal::SignatureNotVerified {
                    message: signature_message(&reason).to_string(),
                    reason,
                }));
            }
            let kept_by = if verified { None } else { actor.user_id() };
            let details = xml_details(&read, None, kept_by);
            signature = Some(details.signature);
            xml_change = Some(Box::new(XmlChange {
                data: received_from(&read.data),
                details,
                duplicatas: duplicatas_of(&read.data),
                file: inline(FileKind::ReceivedXml, bytes),
                supersede: false,
                expected_xml_sha256: None,
                keep_duplicatas: false,
            }));
            added.push("xml");
        }
    }
    let pdf = match input.pdf {
        Some(_) if note.has_pdf => {
            ignored.push("pdf");
            None
        }
        Some(bytes) => {
            added.push("pdf");
            Some(inline(FileKind::ReceivedPdf, bytes))
        }
        None => None,
    };
    let kept = kept_purchase(sources.finance.as_ref(), company_id, note).await?;
    if let (Some(kept), Some(asked)) = (kept, input.link)
        && asked != InvoiceOperation::Purchase(kept)
    {
        return Err(has_purchase(actor, kept));
    }
    let link = kept.map(InvoiceOperation::Purchase).or(input.link);
    let write = NoteWrite::Change {
        invoice_id: note.invoice_id,
        restore: true,
        xml: xml_change,
        details: None,
        pdf,
        link,
    };
    let mut actions = vec![
        ActionPerformed::new(actor, "fiscal.invoice.restore", "invoice", note.invoice_id)
            .before(json!({ "deleted": true }))
            .after(json!({
                "deleted": false,
                "files_added": added,
                "ignored": ignored,
                "signature": signature,
            })),
    ];
    let linked = note.purchase_id.map(InvoiceOperation::Purchase);
    if link != linked {
        let shown = |link: Option<InvoiceOperation>| {
            json!({
                "operation": link.map(|link| link.kind().as_str()),
                "operation_id": link.map(|link| link.id()),
            })
        };
        actions.push(
            ActionPerformed::new(actor, "fiscal.invoice.update", "invoice", note.invoice_id)
                .before(shown(linked))
                .after(shown(link)),
        );
    }
    let guard = FinanceTitleGuard {
        finance: sources.finance.clone(),
        actor,
    };
    match sources
        .invoices
        .restore_received(
            company_id,
            &write,
            &guard,
            &actions,
            attempt.map(|attempt| (attempt, note.invoice_id)),
        )
        .await?
    {
        NoteOutcome::Written { .. } => {}
        NoteOutcome::KeyTaken
        | NoteOutcome::Gone
        | NoteOutcome::Stale
        | NoteOutcome::MonthClosed => {
            return Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict("fiscal.invoices".into()),
            ));
        }
    }
    let data = sources
        .invoices
        .find_by_id(company_id, note.invoice_id)
        .await?
        .ok_or(UseCaseError::NotFound("invoice"))?;
    Ok(Restored::Done {
        data: Box::new(data),
        ignored,
    })
}
