pub mod analysis;
pub mod confirm;
pub mod content;
pub mod create;
pub mod discard;
pub mod get;
pub mod jobs;
pub mod list;
pub mod patch;
pub mod summary;
pub mod upload;
pub mod view;
pub mod zip_entries;

use std::sync::Arc;

use bytes::BytesMut;
use futures_util::StreamExt;
use shared_kernel::nfe::{NfeData, SignatureVerdict};
use shared_kernel::storage::FileStorage;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::note_reader::NoteReader;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::document_directory::DocumentDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::integration_key_directory::IntegrationKeyDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::import_repository::{ImportRepository, KeyedNote};
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::invoice::file_content::file_bytes;
use crate::enterprise::entities::invoice_import::{ImportBatch, ImportRow};
use crate::enterprise::value_objects::import::Creator;
use crate::enterprise::value_objects::invoice::FileKind;

pub const PERMISSION: &str = "invoice:create";
pub const ENTITY: &str = "invoice_import";
pub const FILE_ENTITY: &str = "invoice_import_file";

pub struct ImportDeps {
    pub imports: Arc<dyn ImportRepository>,
    pub invoices: Arc<dyn InvoiceRepository>,
    pub storage: Arc<dyn FileStorage>,
    pub reader: Arc<dyn NoteReader>,
    pub companies: Arc<dyn CompanyDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub finance: Arc<dyn FinanceDirectory>,
    pub documents: Arc<dyn DocumentDirectory>,
    pub keys: Arc<dyn IntegrationKeyDirectory>,
}

pub const IMPORT_PERMISSION: &str = "invoice_import:create";

pub fn may_import(actor: &Actor) -> Result<(), UseCaseError> {
    if actor.has(PERMISSION) || actor.has(IMPORT_PERMISSION) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden(PERMISSION))
    }
}

pub fn may_link_on_attach(actor: &Actor) -> bool {
    actor.has(PERMISSION)
}

pub fn creator(actor: &Actor) -> Result<Creator, UseCaseError> {
    may_import(actor)?;
    Creator::of(actor).ok_or(UseCaseError::Forbidden(PERMISSION))
}

pub async fn own_batch(
    deps: &ImportDeps,
    actor: &Actor,
    id: Uuid,
) -> Result<ImportBatch, UseCaseError> {
    let creator = creator(actor)?;
    deps.imports
        .find(actor.company_id(), &creator, id)
        .await?
        .ok_or(UseCaseError::NotFound(ENTITY))
}

pub fn closed() -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code: "invoice_import_closed",
        message: "Este lote não aceita mais mudanças.".to_string(),
    })
}

pub fn in_progress() -> UseCaseError {
    UseCaseError::Conflict {
        code: "invoice_import_in_progress",
        message: "A importação deste lote já está em andamento.".to_string(),
    }
}

pub fn changed() -> UseCaseError {
    UseCaseError::Conflict {
        code: "invoice_import_changed",
        message: "O lote mudou desde a última leitura. Confira de novo antes de importar."
            .to_string(),
    }
}

pub fn limit(message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code: "invoice_import_limit",
        message: message.to_string(),
    })
}

pub async fn company_documents(
    deps: &ImportDeps,
    company_id: Uuid,
) -> Result<Vec<Document>, UseCaseError> {
    Ok(deps
        .companies
        .documents(&[company_id])
        .await?
        .remove(&company_id)
        .into_iter()
        .collect())
}

/// After a save that answered an error: deletes the stored objects the database has no record of.
/// When that can't be confirmed, they are kept.
async fn delete_unrecorded(
    deps: &ImportDeps,
    company_id: Uuid,
    import_id: Uuid,
    file_id: Uuid,
    keys: &[String],
) {
    let unrecorded = match deps
        .imports
        .unrecorded_objects(company_id, import_id, keys)
        .await
    {
        Ok(unrecorded) => unrecorded,
        Err(_) => {
            let kept: Vec<&str> = keys
                .iter()
                .filter_map(|key| key.rsplit('/').next())
                .collect();
            tracing::warn!(import_file_id = %file_id, kept_file_ids = ?kept, code = "import_object_unconfirmed", "could not tell whether an import was saved; its staged objects are kept");
            return;
        }
    };
    for key in &unrecorded {
        if deps.storage.delete(key).await.is_err() {
            tracing::warn!(import_file_id = %file_id, code = "import_object_orphan", "staged object left for the company purge");
        }
    }
}

pub async fn read_note(
    reader: Arc<dyn NoteReader>,
    bytes: Vec<u8>,
) -> Result<Result<(NfeData, SignatureVerdict), DomainError>, UseCaseError> {
    tokio::task::spawn_blocking(move || reader.read(&bytes))
        .await
        .map_err(|error| UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error))))
}

pub async fn staged_bytes(
    storage: &dyn FileStorage,
    row: &ImportRow,
) -> Result<Option<Vec<u8>>, UseCaseError> {
    let Some(key) = row.storage_key() else {
        return Ok(None);
    };
    let cap = row
        .size_bytes
        .and_then(|size| usize::try_from(size).ok())
        .unwrap_or(0);
    let Some(stored) = storage.get(&key).await? else {
        tracing::warn!(import_file_id = %row.id, code = "import_object_missing", "staged object missing");
        return Ok(None);
    };
    let mut body = stored.body;
    let mut buffer = BytesMut::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        if buffer.len() + chunk.len() > cap {
            tracing::warn!(import_file_id = %row.id, code = "import_object_size", "staged object larger than recorded");
            return Ok(None);
        }
        buffer.extend_from_slice(&chunk);
    }
    let bytes = buffer.to_vec();
    if row.sha256.as_deref() != Some(sha256_hex(&bytes).as_str()) {
        tracing::warn!(import_file_id = %row.id, code = "import_object_digest", "staged object changed");
        return Ok(None);
    }
    Ok(Some(bytes))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub async fn stored_digest(
    deps: &ImportDeps,
    company_id: Uuid,
    note: &KeyedNote,
) -> Result<Option<String>, UseCaseError> {
    if note.signed_digest.is_some() || note.xml_sha256.is_none() {
        return Ok(note.signed_digest.clone());
    }
    let Some(file) = deps
        .invoices
        .file(company_id, note.invoice_id, FileKind::ReceivedXml)
        .await?
    else {
        return Ok(None);
    };
    let bytes = file_bytes(deps.storage.as_ref(), note.invoice_id, file).await?;
    let read = read_note(deps.reader.clone(), bytes.bytes).await?;
    Ok(read.ok().and_then(|(data, _)| {
        data.content_digest
            .map(|digest| digest.as_str().to_string())
    }))
}

#[cfg(test)]
pub(crate) mod tests;
