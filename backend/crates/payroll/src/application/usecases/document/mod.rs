pub mod attach;
pub mod attach_staged;
pub(crate) mod claimed;
pub mod detach;
pub mod get_file;
pub mod precheck;
pub(crate) mod unsaved;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{MediaKind, MediaPolicy, MediaType};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, require_write, sha256_hex};
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::enterprise::entities::document::NewDocument;
use crate::enterprise::entities::run::Run;
use crate::enterprise::value_objects::kinds::DocumentPurpose;

use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run_document::RunDocument;

pub const ACCOUNTANT_REPORT: MediaPolicy = MediaPolicy {
    kinds: &[MediaKind::Document],
    refused_message: "Envie o relatório do contador em PDF.",
    max_bytes: None,
};

async fn attachable_run(
    run_repository: &dyn RunRepository,
    actor: &Actor,
    run_id: Uuid,
) -> Result<Run, UseCaseError> {
    require_write(actor, PAYROLL_CREATE)?;
    run_repository
        .find(actor.company_id(), run_id)
        .await?
        .ok_or(UseCaseError::NotFound("payroll_run"))
}

async fn attached(
    document_repository: &dyn DocumentRepository,
    run: &Run,
    sha256: &str,
) -> Result<Option<(RunDocument, Document)>, UseCaseError> {
    Ok(document_repository
        .run_documents(run.company_id(), run.id())
        .await?
        .into_iter()
        .find(|(_, document)| document.sha256() == sha256 && document.purged_at().is_none()))
}

fn check_report(bytes: &[u8]) -> Result<MediaType, DomainError> {
    let media = MediaType::sniff_for(bytes, &ACCOUNTANT_REPORT)?;
    ACCOUNTANT_REPORT.check_size(media, bytes.len() as u64)?;
    Ok(media)
}

fn report_date(
    run: &Run,
    requested: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<Option<NaiveDate>, DomainError> {
    let document_date =
        requested.or_else(|| run.competence().last_day().map(|last| last.min(today)));
    if document_date.is_some_and(|date| date < run.competence().first_day() || date > today) {
        return Err(DomainError::Invalid {
            field: "document_date",
            message: "A data do relatório vai do primeiro dia da competência até hoje.".to_string(),
        });
    }
    Ok(document_date)
}

struct NewReport {
    document: Document,
    link: RunDocument,
    action: ActionPerformed,
}

fn new_report(
    actor: &Actor,
    run: &Run,
    media: MediaType,
    bytes: &[u8],
    document_date: Option<NaiveDate>,
    now: DateTime<Utc>,
) -> Result<NewReport, DomainError> {
    let company_id = actor.company_id();
    let document = Document::new(NewDocument {
        company_id,
        purpose: DocumentPurpose::AccountantReport,
        media_type: media.mime(),
        size_bytes: bytes.len() as u64,
        sha256: &sha256_hex(bytes),
        document_date,
        uploaded_by: actor_id(actor),
        now,
    })?;
    let link = RunDocument::new(company_id, run.id(), document.id(), actor_id(actor), now);
    let action = ActionPerformed::new(
        actor,
        "payroll.run.document_attach",
        "payroll_run",
        run.id(),
    )
    .after(document_json(&link, &document))
    .read_permission(AUDIT_READ_PERMISSION);
    Ok(NewReport {
        document,
        link,
        action,
    })
}

pub fn document_json(link: &RunDocument, document: &Document) -> Value {
    json!({
        "run_id": link.run_id(),
        "document_id": document.id(),
        "purpose": document.purpose().as_str(),
        "media_type": document.media_type(),
        "size_bytes": document.size_bytes(),
        "sha256": document.sha256(),
        "document_date": document.document_date(),
        "detached": link.detached().is_some(),
    })
}
