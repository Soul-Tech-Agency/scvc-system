use bytes::{Bytes, BytesMut};
use chrono::NaiveDate;
use futures_util::{StreamExt, stream};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::retention::purgeable_through;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::note_maintenance::NoteMaintenance;
use crate::application::usecases::import::sha256_hex;
use crate::enterprise::entities::invoice_import::object_key;

const PAGE: i64 = 500;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Purged {
    pub notes: usize,
    pub objects: usize,
}

pub async fn purge_expired_notes(
    maintenance: &dyn NoteMaintenance,
    storage: &dyn FileStorage,
    today_brasilia: NaiveDate,
    enabled: bool,
) -> Result<Purged, UseCaseError> {
    let mut purged = Purged::default();
    if !enabled {
        return Ok(purged);
    }
    let through = purgeable_through(today_brasilia);
    let mut after = None;
    loop {
        let notes = maintenance.removed_through(through, after, PAGE).await?;
        let Some(last) = notes.last() else {
            break;
        };
        after = Some((last.issued_on, last.invoice_id));
        for note in &notes {
            let actor = Actor::system(None, note.company_id);
            let action = ActionPerformed::new(&actor, "fiscal.invoice.purge", "invoice", note.invoice_id)
                .after(json!({ "id": note.invoice_id, "reason": "retention", "issued_on": note.issued_on }));
            let keys = maintenance.purge_retained(note, through, &action).await?;
            purged.notes += 1;
            for key in keys {
                if storage.delete(&key).await.is_ok() {
                    purged.objects += 1;
                }
            }
        }
    }
    Ok(purged)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    pub moved: usize,
    pub mismatched: usize,
}

async fn read_back(
    storage: &dyn FileStorage,
    key: &str,
    cap: usize,
) -> Result<Option<Vec<u8>>, UseCaseError> {
    let Some(stored) = storage.get(key).await? else {
        return Ok(None);
    };
    let mut body = stored.body;
    let mut buffer = BytesMut::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        if buffer.len() + chunk.len() > cap {
            return Ok(None);
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(Some(buffer.to_vec()))
}

pub async fn move_files(
    maintenance: &dyn NoteMaintenance,
    storage: &dyn FileStorage,
    limit: i64,
) -> Result<Moved, UseCaseError> {
    let mut moved = Moved::default();
    let mut after = None;
    loop {
        let files = maintenance.inline_received(after, limit).await?;
        let Some(last) = files.last() else {
            break;
        };
        after = Some((last.invoice_id, last.kind));
        for file in &files {
            let Some(content) = maintenance.inline_content(file).await? else {
                continue;
            };
            if sha256_hex(&content) != file.sha256 {
                tracing::error!(invoice_id = %file.invoice_id, kind = file.kind.as_str(), code = "fiscal_move_digest_mismatch", "stored file differs from its digest");
                moved.mismatched += 1;
                continue;
            }
            let key = object_key(file.company_id, Uuid::now_v7());
            let cap = content.len();
            let body = stream::once(async move { Ok::<Bytes, UseCaseError>(Bytes::from(content)) })
                .boxed();
            storage.put(&key, body).await?;
            let back = read_back(storage, &key, cap).await?;
            if back.as_deref().map(sha256_hex).as_deref() != Some(file.sha256.as_str()) {
                tracing::error!(invoice_id = %file.invoice_id, kind = file.kind.as_str(), code = "fiscal_move_read_back_mismatch", "object read back differs");
                let _ = storage.delete(&key).await;
                moved.mismatched += 1;
                continue;
            }
            if maintenance.point_to_bucket(file, &key).await? {
                moved.moved += 1;
            } else {
                let _ = storage.delete(&key).await;
            }
        }
    }
    Ok(moved)
}

pub async fn publish_snapshots(maintenance: &dyn NoteMaintenance) -> Result<usize, UseCaseError> {
    let mut published = 0;
    let mut after = None;
    while let Some(last) = maintenance.publish_snapshots(after, PAGE).await? {
        after = Some(last);
        published += 1;
    }
    Ok(published)
}
