use std::time::{Duration, Instant};

use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use futures_util::stream;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::analysis::analyse_xml;
use super::confirm::resume;
use super::upload::check_room;
use super::zip_entries::{Entry, EntryMedia, EntryRefusal, Limits, ZipRefusal, expand};
use super::{
    ENTITY, FILE_ENTITY, ImportDeps, company_documents, delete_unrecorded, sha256_hex, staged_bytes,
};
use crate::application::repositories::traits::import_repository::BatchChanges;
use crate::enterprise::entities::invoice_import::{
    ImportBatch, ImportRow, StagedObject, object_key, place_xml,
};
use crate::enterprise::value_objects::import::{
    ImportMedia, ImportStatus, MAX_EXPAND_ATTEMPTS, MAX_FILES, ResultCode, RowStatus, kept_for,
    stalled_after,
};

const ZIP_BUDGET: Duration = Duration::from_secs(60);
const BATCH: i64 = 50;

pub async fn release(deps: &ImportDeps, keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let pending = match deps.imports.pending_deletions(i64::MAX).await {
        Ok(pending) => pending,
        Err(_) => return,
    };
    for deletion in pending
        .iter()
        .filter(|deletion| keys.contains(&deletion.storage_key))
    {
        if deps.storage.delete(&deletion.storage_key).await.is_ok() {
            let _ = deps.imports.forget_deletion(deletion).await;
        }
    }
}

pub async fn release_pending(deps: &ImportDeps) -> Result<usize, UseCaseError> {
    let mut released = 0;
    for deletion in deps.imports.pending_deletions(500).await? {
        match deps.storage.delete(&deletion.storage_key).await {
            Ok(()) => {
                deps.imports.forget_deletion(&deletion).await?;
                released += 1;
            }
            Err(_) => {
                tracing::warn!(company_id = %deletion.company_id, code = "fiscal_object_delete_failed", "object delete retried later");
            }
        }
    }
    Ok(released)
}

fn refusal_code(refusal: ZipRefusal) -> ResultCode {
    match refusal {
        ZipRefusal::TooManyEntries => ResultCode::ZipTooManyEntries,
        ZipRefusal::TooLarge => ResultCode::ZipTooLarge,
        ZipRefusal::Encrypted => ResultCode::ZipEncrypted,
        ZipRefusal::Method => ResultCode::ZipMethod,
        ZipRefusal::Timeout => ResultCode::ZipTimeout,
        ZipRefusal::Invalid => ResultCode::ZipInvalid,
    }
}

fn entry_code(refusal: EntryRefusal) -> ResultCode {
    match refusal {
        EntryRefusal::Nested => ResultCode::ZipNested,
        EntryRefusal::TooLarge => ResultCode::ZipEntryTooLarge,
        EntryRefusal::UnsupportedMedia => ResultCode::UnsupportedMedia,
    }
}

async fn refuse_zip(
    deps: &ImportDeps,
    zip: &ImportRow,
    code: ResultCode,
    failed_here: bool,
) -> Result<(), UseCaseError> {
    let zip_id = zip.id;
    let tombstones: Vec<String> = zip.storage_key().into_iter().collect();
    let changes = deps
        .imports
        .change(
            zip.company_id,
            zip.import_id,
            Box::new(move |_, rows| {
                let mut updates = Vec::new();
                if let Some(row) = rows
                    .iter_mut()
                    .find(|row| row.id == zip_id && row.status == RowStatus::Expanding)
                {
                    row.analysed(code);
                    row.analysis.failed_here = failed_here;
                    updates.push(row.clone());
                }
                Ok(BatchChanges {
                    updates,
                    tombstones,
                    ..BatchChanges::default()
                })
            }),
        )
        .await?;
    release(deps, &changes.tombstones).await;
    Ok(())
}

/// Zips tried per run: when one fails, the next one (of any company) is tried.
const ZIP_CANDIDATES: i64 = 3;

/// Expands at most one zip per run. A failing zip never blocks the others: what it
/// stored is released, its attempt is counted (it then waits behind the zips with
/// fewer attempts), and the next candidate is tried.
pub async fn expand_zips(deps: &ImportDeps) -> Result<usize, UseCaseError> {
    for zip in deps.imports.expanding(ZIP_CANDIDATES).await? {
        let (company_id, file_id) = (zip.company_id, zip.id);
        if expand_one(deps, zip, &mut || false).await.is_ok() {
            return Ok(1);
        }
        tracing::warn!(
            company_id = %company_id,
            import_file_id = %file_id,
            code = "fiscal_zip_expand_failed",
            "zip expansion failed; retried later"
        );
    }
    Ok(0)
}

pub async fn expand_one(
    deps: &ImportDeps,
    zip: ImportRow,
    slow: &mut (dyn FnMut() -> bool + Send),
) -> Result<(), UseCaseError> {
    let mut written = Vec::new();
    let expanded = expand_staged(deps, &zip, slow, &mut written).await;
    if let Err(error) = &expanded {
        let failed_here = matches!(error, UseCaseError::Gateway { .. });
        expansion_failed(deps, &zip, written, failed_here).await;
    }
    expanded
}

async fn expansion_failed(
    deps: &ImportDeps,
    zip: &ImportRow,
    written: Vec<String>,
    failed_here: bool,
) {
    if !written.is_empty() {
        let unrecorded = written.clone();
        let company_id = zip.company_id;
        let recorded = deps
            .imports
            .change(
                zip.company_id,
                zip.import_id,
                Box::new(move |_, rows| {
                    let tombstones = unrecorded
                        .into_iter()
                        .filter(|key| {
                            !rows
                                .iter()
                                .any(|row| object_key(company_id, row.id) == *key)
                        })
                        .collect();
                    Ok(BatchChanges {
                        tombstones,
                        ..BatchChanges::default()
                    })
                }),
            )
            .await;
        match recorded {
            Ok(changes) => release(deps, &changes.tombstones).await,
            Err(_) => {
                delete_unrecorded(deps, zip.company_id, zip.import_id, zip.id, &written).await;
            }
        }
    }
    if let Ok(attempts) = deps.imports.expand_failed(zip.company_id, zip.id).await
        && attempts >= MAX_EXPAND_ATTEMPTS
    {
        tracing::info!(import_file_id = %zip.id, code = "zip_invalid", "zip refused after repeated failures");
        let _ = refuse_zip(deps, zip, ResultCode::ZipInvalid, failed_here).await;
    }
}

async fn expand_staged(
    deps: &ImportDeps,
    zip: &ImportRow,
    slow: &mut (dyn FnMut() -> bool + Send),
    written: &mut Vec<String>,
) -> Result<(), UseCaseError> {
    let zip = zip.clone();
    let Some(bytes) = staged_bytes(deps.storage.as_ref(), &zip).await? else {
        return refuse_zip(deps, &zip, ResultCode::ZipInvalid, true).await;
    };
    let rows = deps.imports.rows(zip.company_id, zip.import_id).await?;
    let remaining = MAX_FILES.saturating_sub(
        rows.iter()
            .filter(|row| row.counts_as_file() && row.id != zip.id)
            .count(),
    );
    let deadline = Instant::now() + ZIP_BUDGET;
    let slow_hit = slow();
    let expanded = tokio::task::spawn_blocking(move || {
        expand(
            &bytes,
            &Limits {
                remaining_files: remaining,
            },
            &mut || slow_hit || Instant::now() >= deadline,
        )
    })
    .await
    .map_err(|error| UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error))))?;
    let entries = match expanded {
        Ok(entries) => entries,
        Err(refusal) => {
            tracing::info!(import_file_id = %zip.id, code = refusal.code(), "zip refused");
            return refuse_zip(deps, &zip, refusal_code(refusal), false).await;
        }
    };
    let batch = deps.imports.find_any(zip.company_id, zip.import_id).await?;
    let Some(batch) = batch else {
        return Ok(());
    };
    let documents = company_documents(deps, zip.company_id).await?;
    let now = Utc::now();
    let mut staged = Vec::new();
    let mut keys = Vec::new();
    for entry in entries {
        let id = Uuid::now_v7();
        let row = match entry {
            Entry::Refused { name, refusal } => {
                tracing::info!(import_file_id = %zip.id, code = refusal.code(), "zip entry refused");
                let mut row = ImportRow::staged(
                    &batch,
                    id,
                    Some(zip.id),
                    ImportMedia::Other,
                    None,
                    name.map(|name| name.as_str().to_string()),
                    now,
                );
                row.analysed(entry_code(refusal));
                row
            }
            Entry::Accepted { name, media, bytes } => {
                let key = object_key(zip.company_id, id);
                let sha256 = sha256_hex(&bytes);
                let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
                let xml = (media == EntryMedia::Xml).then(|| bytes.clone());
                let body =
                    stream::once(async move { Ok::<Bytes, UseCaseError>(Bytes::from(bytes)) })
                        .boxed();
                deps.storage.put(&key, body).await?;
                written.push(key.clone());
                keys.push(key);
                let media = match media {
                    EntryMedia::Xml => ImportMedia::Xml,
                    EntryMedia::Pdf => ImportMedia::Pdf,
                };
                let mut row = ImportRow::staged(
                    &batch,
                    id,
                    Some(zip.id),
                    media,
                    Some(StagedObject {
                        size_bytes: size,
                        sha256,
                    }),
                    name.map(|name| name.as_str().to_string()),
                    now,
                );
                match xml {
                    Some(bytes) => {
                        analyse_xml(deps, zip.company_id, &documents, &mut row, bytes).await?;
                    }
                    None => row.analysed(ResultCode::PdfPending),
                }
                row
            }
        };
        staged.push(row);
    }
    let zip_id = zip.id;
    let mut tombstones_on_fail = keys.clone();
    tombstones_on_fail.extend(zip.storage_key());
    let zip_key = zip.storage_key();
    let actor = Actor::system(None, zip.company_id);
    let actions: Vec<ActionPerformed> = staged
        .iter()
        .map(|row| {
            ActionPerformed::new(
                &actor,
                "fiscal.invoice_import.file_add",
                FILE_ENTITY,
                row.id,
            )
            .after(json!({
                "id": row.id,
                "import_id": row.import_id,
                "media": row.media.as_str(),
                "size": row.size_bytes,
                "sha256": row.sha256,
                "original_name": row.original_name,
                "parent_file_id": zip_id,
            }))
            .personal_fields(["/original_name"])
        })
        .collect();
    let changes = deps
        .imports
        .change(
            zip.company_id,
            zip.import_id,
            Box::new(move |locked, rows| {
                let still = rows
                    .iter()
                    .any(|row| row.id == zip_id && row.status == RowStatus::Expanding);
                if locked.status != ImportStatus::Open || !still {
                    return Ok(BatchChanges {
                        tombstones: tombstones_on_fail,
                        ..BatchChanges::default()
                    });
                }
                let mut inserts = Vec::new();
                let mut tombstones: Vec<String> = zip_key.into_iter().collect();
                let mut kept_actions = Vec::new();
                for (row, action) in staged.into_iter().zip(actions) {
                    let repeated = row.sha256.is_some()
                        && rows
                            .iter()
                            .chain(inserts.iter())
                            .any(|other| other.is_listed() && other.sha256 == row.sha256);
                    if repeated {
                        tombstones.extend(row.storage_key());
                        continue;
                    }
                    inserts.push(row);
                    kept_actions.push(action);
                }
                let added: i64 = inserts.iter().filter_map(|row| row.size_bytes).sum();
                let mut zip_row = rows
                    .iter()
                    .find(|row| row.id == zip_id)
                    .cloned()
                    .ok_or(UseCaseError::NotFound(FILE_ENTITY))?;
                let others: Vec<ImportRow> = rows
                    .iter()
                    .filter(|row| row.id != zip_id)
                    .cloned()
                    .collect();
                let zip_size = zip_row.size_bytes.unwrap_or(0);
                if let Err(_breach) = check_room(&others, inserts.len(), added - zip_size, -1) {
                    zip_row.analysed(ResultCode::ZipTooManyEntries);
                    tombstones.extend(inserts.iter().filter_map(ImportRow::storage_key));
                    return Ok(BatchChanges {
                        updates: vec![zip_row],
                        tombstones,
                        ..BatchChanges::default()
                    });
                }
                let before = rows.clone();
                for row in inserts.iter_mut() {
                    if row.media == ImportMedia::Xml {
                        place_xml(rows, row);
                    }
                    rows.push(row.clone());
                }
                zip_row.status = RowStatus::Expanded;
                zip_row.result_code = None;
                let mut updates: Vec<ImportRow> = rows
                    .iter()
                    .zip(before.iter())
                    .filter(|(after, before)| after != before)
                    .map(|(after, _)| after.clone())
                    .collect();
                updates.retain(|row| row.id != zip_id);
                updates.push(zip_row);
                Ok(BatchChanges {
                    inserts,
                    updates,
                    tombstones,
                    actions: kept_actions,
                    ..BatchChanges::default()
                })
            }),
        )
        .await?;
    release(deps, &changes.tombstones).await;
    Ok(())
}

async fn stop_key_batch(deps: &ImportDeps, batch: &ImportBatch) -> Result<(), UseCaseError> {
    let actor = Actor::system(None, batch.company_id);
    let action = ActionPerformed::new(&actor, "fiscal.invoice_import.discard", ENTITY, batch.id);
    deps.imports
        .change(
            batch.company_id,
            batch.id,
            Box::new(move |locked, rows| {
                if !matches!(locked.status, ImportStatus::Open | ImportStatus::Confirming) {
                    return Ok(BatchChanges::default());
                }
                let mut updates = Vec::new();
                if locked.status == ImportStatus::Confirming {
                    for row in rows.iter().filter(|row| {
                        row.is_listed()
                            && !row.status.is_final()
                            && !matches!(row.status, RowStatus::Expanded | RowStatus::Expanding)
                    }) {
                        let mut refused = row.clone();
                        refused.status = RowStatus::Refused;
                        refused.result_code = Some(ResultCode::KeyRevoked);
                        updates.push(refused);
                    }
                }
                let mut stopped = locked.clone();
                stopped.status = ImportStatus::Discarded;
                stopped.discarded_at = Some(Utc::now());
                let after = json!({
                    "id": locked.id,
                    "source": locked.source(),
                    "reason": "key_revoked",
                    "rows_refused": updates.len(),
                });
                Ok(BatchChanges {
                    batch: Some(stopped),
                    updates,
                    actions: vec![action.after(after)],
                    ..BatchChanges::default()
                })
            }),
        )
        .await?;
    Ok(())
}

/// G-4: every open or confirming key batch (all pages) whose key is revoked or lost
/// the import right is stopped. A key whose state can't be read is left as is.
pub async fn stop_revoked_keys(deps: &ImportDeps) -> Result<(), UseCaseError> {
    let mut after = None;
    loop {
        let page = deps.imports.key_batches(after, BATCH).await?;
        for batch in &page {
            key_still_active(deps, batch).await?;
        }
        match page.last() {
            Some(last) if i64::try_from(page.len()).unwrap_or(i64::MAX) >= BATCH => {
                after = Some(last.id);
            }
            _ => return Ok(()),
        }
    }
}

/// `Some(true)` active, `Some(false)` stopped now (revoked), `None` unknown.
async fn key_still_active(
    deps: &ImportDeps,
    batch: &ImportBatch,
) -> Result<Option<bool>, UseCaseError> {
    match deps
        .keys
        .is_active(batch.company_id, batch.created_by.id)
        .await
    {
        Ok(true) => Ok(Some(true)),
        Ok(false) => {
            stop_key_batch(deps, batch).await?;
            Ok(Some(false))
        }
        Err(error) => {
            tracing::warn!(import_id = %batch.id, error = %error, "the integration key of a batch could not be checked");
            Ok(None)
        }
    }
}

pub async fn expire_imports(deps: &ImportDeps, now: DateTime<Utc>) -> Result<(), UseCaseError> {
    release_pending(deps).await?;
    stop_revoked_keys(deps).await?;
    for batch in deps
        .imports
        .stalled_confirms(now - stalled_after(), BATCH)
        .await?
    {
        // SEC-L1: a key batch resumes only after its own key check, wherever it sits.
        if batch.created_by.is_integration() && key_still_active(deps, &batch).await? != Some(true)
        {
            continue;
        }
        resume(deps, &batch).await?;
    }
    for batch in deps.imports.due_for_expiry(now, BATCH).await? {
        let changes = deps
            .imports
            .change(
                batch.company_id,
                batch.id,
                Box::new(move |locked, rows| {
                    let mut changes = BatchChanges::default();
                    match locked.status {
                        ImportStatus::Confirming => return Ok(changes),
                        ImportStatus::Open if locked.expires_at <= now => {
                            let mut expired = locked.clone();
                            expired.status = ImportStatus::Expired;
                            changes.batch = Some(expired);
                        }
                        ImportStatus::Open => return Ok(changes),
                        _ => {}
                    }
                    changes.tombstones = rows.iter().filter_map(ImportRow::storage_key).collect();
                    Ok(changes)
                }),
            )
            .await?;
        release(deps, &changes.tombstones).await;
    }
    deps.imports.delete_old(now - kept_for(), 500).await?;
    Ok(())
}
