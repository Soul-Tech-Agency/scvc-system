use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::import_repository::tombstone;
use super::note_writes::{caller_of, note_changed};
use crate::application::repositories::traits::note_maintenance::{
    InlineFile, NoteMaintenance, NoteSnapshot, RetainedNote,
};
use crate::enterprise::value_objects::invoice::FileKind;

const RECEIVED_KINDS: [&str; 3] = ["received_xml", "received_pdf", "received_xml_superseded"];

pub struct PgNoteMaintenance {
    pool: PgPool,
}

impl PgNoteMaintenance {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl NoteMaintenance for PgNoteMaintenance {
    async fn removed_through(
        &self,
        through: NaiveDate,
        after: Option<(NaiveDate, Uuid)>,
        limit: i64,
    ) -> Result<Vec<RetainedNote>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT company_id, id, issued_on FROM fiscal.invoices
             WHERE direction = 'received' AND deleted_at IS NOT NULL AND issued_on <= $1
               AND ($2::date IS NULL OR (issued_on, id) > ($2, $3))
             ORDER BY issued_on, id LIMIT $4",
        )
        .bind(through)
        .bind(after.map(|(date, _)| date))
        .bind(after.map(|(_, id)| id))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(company_id, invoice_id, issued_on)| RetainedNote {
                company_id,
                invoice_id,
                issued_on,
            })
            .collect())
    }

    async fn purge_retained(
        &self,
        note: &RetainedNote,
        through: NaiveDate,
        action: &ActionPerformed,
    ) -> Result<Vec<String>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM fiscal.invoices
             WHERE company_id = $1 AND id = $2 AND direction = 'received'
               AND deleted_at IS NOT NULL AND issued_on <= $3
             FOR UPDATE SKIP LOCKED",
        )
        .bind(note.company_id)
        .bind(note.invoice_id)
        .bind(through)
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Ok(Vec::new());
        }
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT storage_key FROM fiscal.invoice_files
             WHERE invoice_id = $1 AND storage_key IS NOT NULL",
        )
        .bind(note.invoice_id)
        .fetch_all(&mut *tx)
        .await?;
        let event = note_changed(
            &mut tx,
            &caller_of(action),
            note.company_id,
            note.invoice_id,
            true,
            false,
        )
        .await?;
        sqlx::query("DELETE FROM fiscal.invoices WHERE id = $1 AND company_id = $2")
            .bind(note.invoice_id)
            .bind(note.company_id)
            .execute(&mut *tx)
            .await?;
        tombstone(&mut tx, note.company_id, &keys, "retention", None).await?;
        outbox::enqueue(&mut tx, action, &[event]).await?;
        tx.commit().await?;
        Ok(keys)
    }

    async fn inline_received(
        &self,
        after: Option<(Uuid, FileKind)>,
        limit: i64,
    ) -> Result<Vec<InlineFile>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, String, i64, String)> = sqlx::query_as(
            "SELECT i.company_id, f.invoice_id, f.kind, f.size, f.sha256
             FROM fiscal.invoice_files f JOIN fiscal.invoices i ON i.id = f.invoice_id
             WHERE f.kind = ANY($1) AND f.content IS NOT NULL AND f.storage_key IS NULL
               AND ($2::uuid IS NULL OR (f.invoice_id, f.kind) > ($2, $3))
             ORDER BY f.invoice_id, f.kind LIMIT $4",
        )
        .bind(&RECEIVED_KINDS[..])
        .bind(after.map(|(id, _)| id))
        .bind(after.map(|(_, kind)| kind.as_str()))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(company_id, invoice_id, kind, size, sha256)| {
                Ok(InlineFile {
                    company_id,
                    invoice_id,
                    kind: kind.parse().map_err(corrupt)?,
                    size,
                    sha256,
                })
            })
            .collect()
    }

    async fn inline_content(&self, file: &InlineFile) -> Result<Option<Vec<u8>>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT content FROM fiscal.invoice_files
             WHERE invoice_id = $1 AND kind = $2 AND content IS NOT NULL",
        )
        .bind(file.invoice_id)
        .bind(file.kind.as_str())
        .fetch_optional(&self.pool)
        .await?
        .flatten())
    }

    async fn point_to_bucket(&self, file: &InlineFile, key: &str) -> Result<bool, RepositoryError> {
        let updated = sqlx::query(
            "UPDATE fiscal.invoice_files SET storage_key = $4
             WHERE invoice_id = $1 AND kind = $2 AND sha256 = $3
               AND content IS NOT NULL AND storage_key IS NULL",
        )
        .bind(file.invoice_id)
        .bind(file.kind.as_str())
        .bind(&file.sha256)
        .bind(key)
        .execute(&self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    async fn publish_snapshots(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Option<Uuid>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let ids: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT company_id, id FROM fiscal.invoices
             WHERE ($1::uuid IS NULL OR id > $1) ORDER BY id LIMIT $2",
        )
        .bind(after)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        let caller = Caller::system(None);
        let mut events = Vec::new();
        for (company_id, invoice_id) in &ids {
            events
                .push(note_changed(&mut tx, &caller, *company_id, *invoice_id, false, true).await?);
        }
        outbox::enqueue_events(&mut tx, &events).await?;
        tx.commit().await?;
        Ok(ids.last().map(|(_, id)| *id))
    }

    async fn by_access_keys(
        &self,
        company_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<NoteSnapshot>, RepositoryError> {
        let rows: Vec<(Uuid, Option<String>, Option<String>, String, bool)> = sqlx::query_as(
            "SELECT i.id, i.access_key, d.signed_digest, i.direction,
                    CASE WHEN i.direction = 'issued' THEN s.status = 'authorized'
                         ELSE i.deleted_at IS NULL END
             FROM fiscal.invoices i
             LEFT JOIN fiscal.received_invoice_details d ON d.invoice_id = i.id
             LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
             WHERE i.company_id = $1 AND i.access_key = ANY($2)
             ORDER BY i.deleted_at DESC NULLS FIRST, i.id DESC",
        )
        .bind(company_id)
        .bind(keys)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(invoice_id, access_key, signed_digest, direction, active)| NoteSnapshot {
                    invoice_id,
                    access_key,
                    signed_digest,
                    direction,
                    active,
                },
            )
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::FiscalNoteChanged;

    use super::*;
    use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
    use crate::application::repositories::traits::note_maintenance::RetainedNote;
    use crate::application::usecases::fixtures::{date, received, received_data};
    use crate::enterprise::entities::invoice::ReceivedData;
    use crate::infra::database::invoice_repository::PgInvoiceRepository;
    use crate::infra::database::testing::{action, migrate};

    async fn note_events(pool: &PgPool) -> Vec<FiscalNoteChanged> {
        let payloads: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'FiscalNoteChanged' ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        payloads
            .into_iter()
            .map(|payload| serde_json::from_value(payload).unwrap())
            .collect()
    }

    #[sqlx::test(migrations = false)]
    async fn snapshot_events_are_marked_as_replay_and_carry_the_issue_date(pool: PgPool) {
        migrate(&pool).await;
        let note = received(Uuid::now_v7(), None);
        PgInvoiceRepository::new(pool.clone())
            .register_received(&note, &[], &action(note.id()), None)
            .await
            .unwrap();

        PgNoteMaintenance::new(pool.clone())
            .publish_snapshots(None, 100)
            .await
            .unwrap();

        let events = note_events(&pool).await;
        assert_eq!(events.len(), 2);
        assert!(!events[0].replay);
        let snapshot = &events[1];
        assert!(snapshot.replay);
        assert_eq!(snapshot.invoice_id, note.id());
        assert_eq!(snapshot.issued_on, Some(date("2026-10-01")));
        assert_eq!(snapshot.version, events[0].version + 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_typed_change_of_only_the_issue_date_publishes_a_live_change_with_the_new_date(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgInvoiceRepository::new(pool.clone());
        let mut note = received(Uuid::now_v7(), None);
        repository
            .register_received(&note, &[], &action(note.id()), None)
            .await
            .unwrap();
        note.retype(ReceivedData {
            issued_on: date("2026-09-15"),
            ..received_data(1)
        })
        .unwrap();

        repository
            .save(&note, None, &[], &action(note.id()))
            .await
            .unwrap();

        let events = note_events(&pool).await;
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].issued_on, Some(date("2026-10-01")));
        assert!(!events[1].replay);
        assert_eq!(events[1].issued_on, Some(date("2026-09-15")));
    }

    #[sqlx::test(migrations = false)]
    async fn a_retention_purge_publishes_a_live_purged_event_with_the_issue_date(pool: PgPool) {
        migrate(&pool).await;
        let note = received(Uuid::now_v7(), None);
        PgInvoiceRepository::new(pool.clone())
            .register_received(&note, &[], &action(note.id()), None)
            .await
            .unwrap();
        sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
            .bind(note.id())
            .execute(&pool)
            .await
            .unwrap();
        let retained = RetainedNote {
            company_id: note.company_id(),
            invoice_id: note.id(),
            issued_on: note.issued_on(),
        };

        PgNoteMaintenance::new(pool.clone())
            .purge_retained(&retained, date("2030-01-01"), &action(note.id()))
            .await
            .unwrap();

        let events = note_events(&pool).await;
        let purged = events.last().unwrap();
        assert_eq!(purged.status, "purged");
        assert!(!purged.replay);
        assert_eq!(purged.issued_on, Some(date("2026-10-01")));
    }

    #[sqlx::test(migrations = false)]
    async fn every_snapshot_of_a_second_run_is_a_replay_with_a_higher_version(pool: PgPool) {
        migrate(&pool).await;
        let note = received(Uuid::now_v7(), None);
        PgInvoiceRepository::new(pool.clone())
            .register_received(&note, &[], &action(note.id()), None)
            .await
            .unwrap();
        let maintenance = PgNoteMaintenance::new(pool.clone());

        maintenance.publish_snapshots(None, 100).await.unwrap();
        maintenance.publish_snapshots(None, 100).await.unwrap();

        let events = note_events(&pool).await;
        assert_eq!(events.len(), 3);
        assert!(events[1..].iter().all(|event| event.replay));
        assert!(events[2].version > events[1].version);
    }
}
