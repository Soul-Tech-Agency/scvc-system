use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::analysis::{analyse_xml, existing_of, target};
use super::jobs::release;
use super::{
    ENTITY, FILE_ENTITY, ImportDeps, changed, closed, company_documents, in_progress, own_batch,
    staged_bytes,
};
use crate::application::repositories::traits::import_repository::BatchChanges;
use crate::enterprise::entities::invoice_import::{
    ImportBatch, ImportRow, discard, place_pdf, release_pairs, repeats_of,
};
use crate::enterprise::value_objects::import::{ImportMedia, ImportStatus, ResultCode};

pub struct DiscardImportUseCase {
    deps: Arc<ImportDeps>,
}

fn refuse(batch: &ImportBatch) -> Option<UseCaseError> {
    match batch.status {
        ImportStatus::Open if batch.accepts_changes(Utc::now()) => None,
        ImportStatus::Confirming => Some(in_progress()),
        _ => Some(closed()),
    }
}

fn discarded_set(rows: &[ImportRow], target: Uuid) -> Vec<Uuid> {
    let mut ids = vec![target];
    ids.extend(
        rows.iter()
            .filter(|row| row.parent_file_id == Some(target) && row.is_listed())
            .map(|row| row.id),
    );
    ids
}

fn candidates(rows: &[ImportRow], discarded: &[Uuid]) -> Vec<(Uuid, Uuid)> {
    discarded
        .iter()
        .filter_map(|gone| {
            repeats_of(rows, *gone)
                .into_iter()
                .find(|repeat| !discarded.contains(repeat))
                .map(|repeat| (*gone, repeat))
        })
        .collect()
}

impl DiscardImportUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn batch(&self, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        let batch = own_batch(&self.deps, actor, id).await?;
        if batch.status == ImportStatus::Discarded {
            return Ok(());
        }
        if let Some(error) = refuse(&batch) {
            return Err(error);
        }
        let action_actor =
            ActionPerformed::new(actor, "fiscal.invoice_import.discard", ENTITY, batch.id);
        let changes = self
            .deps
            .imports
            .change(
                actor.company_id(),
                batch.id,
                Box::new(move |locked, rows| {
                    if locked.status == ImportStatus::Discarded {
                        return Ok(BatchChanges::default());
                    }
                    if let Some(error) = refuse(locked) {
                        return Err(error);
                    }
                    let mut batch = locked.clone();
                    batch.status = ImportStatus::Discarded;
                    batch.discarded_at = Some(Utc::now());
                    let listed = rows.iter().filter(|row| row.is_listed()).count();
                    let tombstones = rows.iter().filter_map(ImportRow::storage_key).collect();
                    Ok(BatchChanges {
                        batch: Some(batch),
                        tombstones,
                        actions: vec![
                            action_actor.after(json!({ "id": locked.id, "rows": listed })),
                        ],
                        ..BatchChanges::default()
                    })
                }),
            )
            .await?;
        release(&self.deps, &changes.tombstones).await;
        Ok(())
    }

    pub async fn file(&self, actor: &Actor, id: Uuid, file_id: Uuid) -> Result<(), UseCaseError> {
        let batch = own_batch(&self.deps, actor, id).await?;
        if let Some(error) = refuse(&batch) {
            return Err(error);
        }
        for attempt in 0..2 {
            match self.discard_file(actor, &batch, file_id).await {
                Err(Retry::Again) if attempt == 0 => continue,
                Err(Retry::Again) => return Err(changed()),
                Err(Retry::Fail(error)) => return Err(error),
                Ok(()) => return Ok(()),
            }
        }
        Err(changed())
    }

    async fn discard_file(
        &self,
        actor: &Actor,
        batch: &ImportBatch,
        file_id: Uuid,
    ) -> Result<(), Retry> {
        let company_id = actor.company_id();
        let rows = self.deps.imports.rows(company_id, batch.id).await?;
        let Some(row) = rows.iter().find(|row| row.id == file_id) else {
            return Err(Retry::Fail(UseCaseError::NotFound(FILE_ENTITY)));
        };
        if !row.is_listed() {
            return Ok(());
        }
        let discarded = discarded_set(&rows, file_id);
        let promotions = candidates(&rows, &discarded);
        let documents = company_documents(&self.deps, company_id).await?;
        let mut analysed: HashMap<Uuid, ImportRow> = HashMap::new();
        for (_, candidate) in &promotions {
            let Some(original) = rows.iter().find(|row| row.id == *candidate) else {
                continue;
            };
            let mut fresh = original.clone();
            fresh.duplicate_of = None;
            fresh.analysis = Default::default();
            match fresh.media {
                ImportMedia::Xml => match staged_bytes(self.deps.storage.as_ref(), &fresh).await? {
                    Some(bytes) => {
                        analyse_xml(&self.deps, company_id, &documents, &mut fresh, bytes).await?;
                    }
                    None => fresh.analysed(ResultCode::InvalidFile),
                },
                ImportMedia::Pdf => {
                    fresh.analysis.fields = original.analysis.fields.clone();
                    let existing = match &fresh.access_key {
                        Some(key) => target(
                            &self
                                .deps
                                .imports
                                .notes_by_keys(company_id, std::slice::from_ref(key))
                                .await?,
                        )
                        .map(existing_of),
                        None => None,
                    };
                    let others: Vec<ImportRow> = rows
                        .iter()
                        .filter(|row| !discarded.contains(&row.id) && row.id != fresh.id)
                        .cloned()
                        .collect();
                    place_pdf(&others, &mut fresh, existing);
                }
                ImportMedia::Zip | ImportMedia::Other => continue,
            }
            analysed.insert(*candidate, fresh);
        }
        let media = row.media;
        let sha256 = row.sha256.clone();
        let action = ActionPerformed::new(
            actor,
            "fiscal.invoice_import.file_discard",
            FILE_ENTITY,
            file_id,
        )
        .after(json!({ "id": file_id, "media": media.as_str(), "sha256": sha256 }));
        let expected = promotions.clone();
        let changes = self
            .deps
            .imports
            .change(
                company_id,
                batch.id,
                Box::new(move |locked, rows| {
                    if let Some(error) = refuse(locked) {
                        return Err(error);
                    }
                    let Some(current) = rows.iter().find(|row| row.id == file_id) else {
                        return Err(UseCaseError::NotFound(FILE_ENTITY));
                    };
                    if !current.is_listed() {
                        return Ok(BatchChanges::default());
                    }
                    let discarded = discarded_set(rows, file_id);
                    if candidates(rows, &discarded) != expected {
                        return Err(UseCaseError::Conflict {
                            code: "retry",
                            message: String::new(),
                        });
                    }
                    let before = rows.clone();
                    discard(rows, file_id);
                    for (gone, candidate) in &expected {
                        let remaining = repeats_of(rows, *gone);
                        if let (Some(fresh), Some(slot)) = (
                            analysed.get(candidate),
                            rows.iter_mut().find(|row| row.id == *candidate),
                        ) {
                            *slot = fresh.clone();
                        }
                        for repeat in remaining.iter().filter(|repeat| *repeat != candidate) {
                            if let Some(slot) = rows.iter_mut().find(|row| row.id == *repeat) {
                                slot.duplicate_of = Some(*candidate);
                            }
                        }
                        let promoted_xml = rows
                            .iter()
                            .find(|row| row.id == *candidate)
                            .is_some_and(|row| row.media == ImportMedia::Xml && !row.is_refused());
                        release_pairs(rows, *gone, promoted_xml.then_some(*candidate));
                    }
                    for gone in &discarded {
                        if !expected.iter().any(|(first, _)| first == gone) {
                            release_pairs(rows, *gone, None);
                        }
                    }
                    let tombstones = rows
                        .iter()
                        .filter(|row| discarded.contains(&row.id))
                        .filter_map(ImportRow::storage_key)
                        .collect();
                    let updates = rows
                        .iter()
                        .zip(before.iter())
                        .filter(|(after, before)| after != before)
                        .map(|(after, _)| after.clone())
                        .collect();
                    Ok(BatchChanges {
                        updates,
                        tombstones,
                        actions: vec![action],
                        ..BatchChanges::default()
                    })
                }),
            )
            .await;
        match changes {
            Ok(changes) => {
                release(&self.deps, &changes.tombstones).await;
                Ok(())
            }
            Err(UseCaseError::Conflict { code: "retry", .. }) => Err(Retry::Again),
            Err(error) => Err(Retry::Fail(error)),
        }
    }
}

enum Retry {
    Again,
    Fail(UseCaseError),
}

impl From<UseCaseError> for Retry {
    fn from(error: UseCaseError) -> Self {
        Retry::Fail(error)
    }
}

impl From<shared_kernel::RepositoryError> for Retry {
    fn from(error: shared_kernel::RepositoryError) -> Self {
        Retry::Fail(error.into())
    }
}
