use std::sync::{Arc, Mutex};

use bytes::Bytes;
use chrono::Utc;
use futures_util::stream::Fuse;
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, MediaKind, MediaPolicy, MediaType, OriginalName};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::analysis::analyse_xml;
use super::view::{enrich, row_json};
use super::{
    FILE_ENTITY, ImportDeps, closed, company_documents, delete_unrecorded, in_progress, limit,
    own_batch,
};
use crate::application::repositories::traits::import_repository::{
    BatchChanges, IdempotencyEntry, idempotency_reused,
};
use crate::application::usecases::invalid;
use crate::enterprise::entities::invoice_import::{
    ImportBatch, ImportRow, StagedObject, object_key, place_xml,
};
use crate::enterprise::value_objects::import::Creator;
use crate::enterprise::value_objects::import::{
    ImportMedia, ImportStatus, MAX_FILES, MAX_PDF_BYTES, MAX_PENDING_ZIPS, MAX_STAGED_BYTES,
    MAX_XML_BYTES, MAX_ZIP_BYTES, ResultCode, RowStatus,
};

pub const IMPORT_POLICY: MediaPolicy = MediaPolicy {
    kinds: &[MediaKind::Document, MediaKind::Archive],
    refused_message: "Envie o XML ou o PDF da nota, ou um .zip com eles.",
    max_bytes: Some(MAX_ZIP_BYTES),
};

pub const FILES_LIMIT: &str = "O lote já tem 100 arquivos. Abra outro lote para o restante.";
pub const BYTES_LIMIT: &str = "O lote passa de 200 MB enviados. Abra outro lote para o restante.";
pub const ZIPS_LIMIT: &str = "Espere os .zip enviados terminarem de abrir antes de enviar outro.";
const SNIFF_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadAnswer {
    Created,
    SameBytes,
    Expanding,
}

pub struct UploadRequest {
    pub id: Uuid,
    pub file_name: Option<String>,
    pub declared_length: Option<u64>,
    pub idempotency_key: Option<Uuid>,
    pub body: ByteStream,
}

pub struct UploadResponse {
    pub answer: UploadAnswer,
    pub data: Value,
}

pub struct UploadImportFileUseCase {
    deps: Arc<ImportDeps>,
}

/// An object stored before its row. Until `saved`, dropping it (an early return, or the request
/// was interrupted) deletes the object in the background, only when the database has no record.
struct Unsaved {
    deps: Arc<ImportDeps>,
    company_id: Uuid,
    import_id: Uuid,
    file_id: Uuid,
    key: String,
    done: bool,
}

impl Unsaved {
    fn saved(mut self) {
        self.done = true;
    }

    /// For an object that surely has no record.
    async fn discard(mut self) {
        if self.deps.storage.delete(&self.key).await.is_err() {
            tracing::warn!(import_file_id = %self.file_id, code = "import_object_orphan", "staged object left for the company purge");
        }
        self.done = true;
    }

    async fn discard_unless_saved(mut self) {
        delete_unrecorded(
            &self.deps,
            self.company_id,
            self.import_id,
            self.file_id,
            std::slice::from_ref(&self.key),
        )
        .await;
        self.done = true;
    }
}

impl Drop for Unsaved {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let deps = self.deps.clone();
            let (company_id, import_id, file_id) = (self.company_id, self.import_id, self.file_id);
            let key = std::mem::take(&mut self.key);
            runtime.spawn(async move {
                delete_unrecorded(&deps, company_id, import_id, file_id, &[key]).await;
            });
        }
    }
}

pub fn media_of(media: MediaType) -> Option<ImportMedia> {
    match media {
        MediaType::Xml => Some(ImportMedia::Xml),
        MediaType::Pdf => Some(ImportMedia::Pdf),
        MediaType::Zip => Some(ImportMedia::Zip),
        _ => None,
    }
}

pub fn limit_of(media: ImportMedia) -> u64 {
    match media {
        ImportMedia::Xml => MAX_XML_BYTES,
        ImportMedia::Pdf => MAX_PDF_BYTES,
        ImportMedia::Zip | ImportMedia::Other => MAX_ZIP_BYTES,
    }
}

fn too_large(media: ImportMedia) -> UseCaseError {
    invalid(
        "file",
        match media {
            ImportMedia::Xml => "O XML passa de 1 MB. Escolha um arquivo menor.",
            ImportMedia::Pdf => "O PDF passa de 5 MB. Escolha um arquivo menor.",
            ImportMedia::Zip | ImportMedia::Other => {
                "O .zip passa de 50 MB. Divida os arquivos em mais de um .zip."
            }
        },
    )
}

fn refuse_closed(batch: &ImportBatch) -> UseCaseError {
    match batch.status {
        ImportStatus::Confirming => in_progress(),
        _ => closed(),
    }
}

pub fn check_room(
    rows: &[ImportRow],
    added_files: usize,
    added_bytes: i64,
    added_zips: i64,
) -> Result<(), UseCaseError> {
    let files = rows.iter().filter(|row| row.counts_as_file()).count();
    if files + added_files > MAX_FILES {
        return Err(limit(FILES_LIMIT));
    }
    let staged: i64 = rows
        .iter()
        .filter(|row| row.object_deleted_at.is_none())
        .filter_map(|row| row.size_bytes)
        .sum();
    if staged + added_bytes > MAX_STAGED_BYTES {
        return Err(limit(BYTES_LIMIT));
    }
    let zips = rows
        .iter()
        .filter(|row| row.media == ImportMedia::Zip && row.status == RowStatus::Expanding)
        .count() as i64;
    if zips + added_zips > MAX_PENDING_ZIPS {
        return Err(limit(ZIPS_LIMIT));
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    size: u64,
    hasher: Sha256,
    kept: Vec<u8>,
    over: bool,
}

/// Reads up to `SNIFF_BYTES`; a shorter file is read to its end, so `body` must be fused: it is
/// chained after the prefix and polled again.
async fn first_bytes(body: &mut Fuse<ByteStream>) -> Result<Vec<u8>, UseCaseError> {
    let mut prefix = Vec::new();
    while prefix.len() < SNIFF_BYTES {
        match body.next().await {
            Some(chunk) => prefix.extend_from_slice(&chunk?),
            None => break,
        }
    }
    Ok(prefix)
}

impl UploadImportFileUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UploadRequest,
    ) -> Result<UploadResponse, UseCaseError> {
        let batch = own_batch(&self.deps, actor, request.id).await?;
        let now = Utc::now();
        if !batch.accepts_changes(now) {
            return Err(refuse_closed(&batch));
        }
        let rows = self.deps.imports.rows(actor.company_id(), batch.id).await?;
        let declared = request
            .declared_length
            .map(|length| i64::try_from(length).unwrap_or(i64::MAX))
            .unwrap_or(0);
        check_room(&rows, 1, declared, 0)?;

        let mut body = request.body.fuse();
        let prefix = first_bytes(&mut body).await?;
        let sniffed =
            MediaType::sniff_for(&prefix, &IMPORT_POLICY).map_err(|error| match error {
                DomainError::Invalid { message, .. } => invalid("file", &message),
                other => UseCaseError::Domain(other),
            })?;
        let media =
            media_of(sniffed).ok_or_else(|| invalid("file", IMPORT_POLICY.refused_message))?;
        let cap = limit_of(media);
        if request
            .declared_length
            .is_some_and(|length| length > cap + 64 * 1024)
        {
            return Err(too_large(media));
        }
        if media == ImportMedia::Zip {
            check_room(&rows, 1, declared, 1)?;
        }

        let file_id = Uuid::now_v7();
        let key = object_key(actor.company_id(), file_id);
        let tally = Arc::new(Mutex::new(Tally::default()));
        let keep = media == ImportMedia::Xml;
        let counted = {
            let tally = tally.clone();
            stream::once(async move { Ok(Bytes::from(prefix)) })
                .chain(body)
                .map(move |chunk: Result<Bytes, UseCaseError>| {
                    let chunk = chunk?;
                    let mut state = tally.lock().map_err(|_| too_large(media))?;
                    state.size += chunk.len() as u64;
                    if state.size > cap {
                        state.over = true;
                        return Err(too_large(media));
                    }
                    state.hasher.update(&chunk);
                    if keep {
                        state.kept.extend_from_slice(&chunk);
                    }
                    Ok(chunk)
                })
                .boxed()
        };
        let unsaved = Unsaved {
            deps: self.deps.clone(),
            company_id: actor.company_id(),
            import_id: batch.id,
            file_id,
            key: key.clone(),
            done: false,
        };
        let stored = self.deps.storage.put(&key, counted).await;
        let (size, sha256, kept, over) = {
            let mut state = tally.lock().map_err(|_| too_large(media))?;
            let hasher = std::mem::take(&mut state.hasher);
            (
                state.size,
                hasher
                    .finalize()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
                std::mem::take(&mut state.kept),
                state.over,
            )
        };
        if let Err(error) = stored {
            unsaved.discard().await;
            return Err(if over { too_large(media) } else { error });
        }

        let idempotency = match request.idempotency_key {
            Some(idempotency_key) => {
                let caller =
                    Creator::of(actor).ok_or(UseCaseError::Forbidden(super::PERMISSION))?;
                let used = self
                    .deps
                    .imports
                    .idempotency(actor.company_id(), batch.id, &caller, idempotency_key)
                    .await?;
                if used
                    .iter()
                    .any(|entry| entry.import_id == batch.id && entry.request_hash != sha256)
                {
                    unsaved.discard().await;
                    return Err(idempotency_reused());
                }
                Some((caller, idempotency_key))
            }
            None => None,
        };
        let original_name = request
            .file_name
            .as_deref()
            .and_then(OriginalName::new)
            .map(|name| name.as_str().to_string());
        let mut row = ImportRow::staged(
            &batch,
            file_id,
            None,
            media,
            Some(StagedObject {
                size_bytes: i64::try_from(size).unwrap_or(i64::MAX),
                sha256: sha256.clone(),
            }),
            original_name,
            now,
        );
        match media {
            ImportMedia::Xml => {
                let documents = company_documents(&self.deps, actor.company_id()).await?;
                analyse_xml(&self.deps, actor.company_id(), &documents, &mut row, kept).await?;
            }
            ImportMedia::Pdf => row.analysed(ResultCode::PdfPending),
            ImportMedia::Zip | ImportMedia::Other => {
                row.status = RowStatus::Expanding;
                row.result_code = None;
            }
        }

        let action = ActionPerformed::new(
            actor,
            "fiscal.invoice_import.file_add",
            FILE_ENTITY,
            file_id,
        )
        .after(json!({
            "id": file_id,
            "import_id": batch.id,
            "media": media.as_str(),
            "size": size,
            "sha256": sha256,
            "original_name": row.original_name,
            "parent_file_id": null,
        }))
        .personal_fields(["/original_name"]);
        let placed = row.clone();
        let changed =
            self.deps
                .imports
                .change(
                    actor.company_id(),
                    batch.id,
                    Box::new(move |locked, rows| {
                        if !locked.accepts_changes(Utc::now()) {
                            return Err(refuse_closed(locked));
                        }
                        let entry = |file_id: Uuid| {
                            idempotency.map(|(caller, key)| IdempotencyEntry {
                                import_id: locked.id,
                                caller,
                                key,
                                request_hash: placed.sha256.clone().unwrap_or_default(),
                                file_id,
                            })
                        };
                        if let Some(same) = rows.iter().find(|existing| {
                            existing.is_listed() && existing.sha256 == placed.sha256
                        }) {
                            return Ok(BatchChanges {
                                found: Some(same.clone()),
                                idempotency: entry(same.id),
                                ..BatchChanges::default()
                            });
                        }
                        let idempotency = entry(placed.id);
                        let zips = i64::from(placed.media == ImportMedia::Zip);
                        check_room(rows, 1, placed.size_bytes.unwrap_or(0), zips)?;
                        let mut placed = placed;
                        let before = rows.clone();
                        if placed.media == ImportMedia::Xml {
                            place_xml(rows, &mut placed);
                        }
                        let updates = rows
                            .iter()
                            .zip(before.iter())
                            .filter(|(after, before)| after != before)
                            .map(|(after, _)| after.clone())
                            .collect();
                        Ok(BatchChanges {
                            inserts: vec![placed],
                            updates,
                            actions: vec![action],
                            idempotency,
                            ..BatchChanges::default()
                        })
                    }),
                )
                .await;
        let changes = match changed {
            Ok(changes) => changes,
            Err(error) => {
                unsaved.discard_unless_saved().await;
                return Err(error);
            }
        };
        let (answer, shown) = match changes.found {
            Some(same) => {
                unsaved.discard().await;
                (UploadAnswer::SameBytes, same)
            }
            None => {
                unsaved.saved();
                let inserted = changes.inserts.into_iter().next().unwrap_or(row);
                let answer = if inserted.media == ImportMedia::Zip {
                    UploadAnswer::Expanding
                } else {
                    UploadAnswer::Created
                };
                (answer, inserted)
            }
        };
        let documents = company_documents(&self.deps, actor.company_id()).await?;
        let enrichment =
            enrich(&self.deps, actor, std::slice::from_ref(&shown), &documents).await?;
        Ok(UploadResponse {
            answer,
            data: row_json(&shown, &enrichment, &documents),
        })
    }
}
