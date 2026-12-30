use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{conflict, corrupt, expect_one};
use crate::application::repositories::traits::harvest_record_repository::{
    HarvestRecordFilter, HarvestRecordRepository, HarvestTotals,
};
use crate::enterprise::entities::harvest_record::{
    HarvestRecord, LinkedTicket, StoredHarvestRecord,
};

#[derive(sqlx::FromRow)]
struct HarvestRecordRow {
    id: Uuid,
    company_id: Uuid,
    planting_id: Uuid,
    harvested_on: NaiveDate,
    net_grams: i64,
    final_grams: i64,
    destination_id: Option<Uuid>,
    ticket_code: Option<String>,
    ticket_company_id: Option<Uuid>,
    ticket_id: Option<Uuid>,
    ticket_scale_code: Option<String>,
    ticket_weighed_on: Option<NaiveDate>,
    ticket_net_grams: Option<i64>,
    ticket_final_grams: Option<i64>,
    notes: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl HarvestRecordRow {
    fn into_record(self) -> Result<HarvestRecord, RepositoryError> {
        let ticket = match (
            self.ticket_company_id,
            self.ticket_id,
            self.ticket_scale_code,
            self.ticket_weighed_on,
            self.ticket_net_grams,
            self.ticket_final_grams,
        ) {
            (
                Some(company_id),
                Some(id),
                Some(code),
                Some(weighed_on),
                Some(net_grams),
                Some(final_grams),
            ) => Some(LinkedTicket {
                company_id,
                id,
                code,
                weighed_on,
                net_grams,
                final_grams,
            }),
            _ => None,
        };
        HarvestRecord::restore(StoredHarvestRecord {
            id: self.id,
            company_id: self.company_id,
            planting_id: self.planting_id,
            harvested_on: self.harvested_on,
            net_grams: self.net_grams,
            final_grams: self.final_grams,
            destination_id: self.destination_id,
            ticket_code: self.ticket_code,
            ticket,
            notes: self.notes,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

macro_rules! columns {
    () => {
        "h.id, h.company_id, h.planting_id, h.harvested_on, h.net_grams, h.final_grams,
         h.destination_id, h.ticket_code, h.ticket_company_id, h.ticket_id, h.ticket_scale_code,
         h.ticket_weighed_on, h.ticket_net_grams, h.ticket_final_grams, h.notes, h.version,
         h.created_at, h.deleted_at"
    };
}

macro_rules! filter {
    () => {
        " FROM farming.harvest_records h
         JOIN farming.plantings pl ON pl.id = h.planting_id
         JOIN farming.fields f ON f.id = pl.field_id
         WHERE h.company_id = $1 AND h.deleted_at IS NULL
           AND ($2::uuid IS NULL OR h.planting_id = $2)
           AND ($3::uuid IS NULL OR pl.field_id = $3)
           AND ($4::uuid IS NULL OR pl.harvest_id = $4)
           AND ($5::uuid IS NULL OR f.property_id = $5)
           AND ($6::uuid IS NULL OR h.destination_id = $6)
           AND ($7::text IS NULL OR lower(btrim(h.ticket_code)) = lower(btrim($7)))
           AND ($8::date IS NULL OR h.harvested_on >= $8)
           AND ($9::date IS NULL OR h.harvested_on <= $9)"
    };
}

pub struct PgHarvestRecordRepository {
    pool: PgPool,
}

fn parse_sum(sum: &str) -> Result<i128, RepositoryError> {
    sum.parse()
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))
}

impl PgHarvestRecordRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl HarvestRecordRepository for PgHarvestRecordRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<HarvestRecord>, RepositoryError> {
        let row: Option<HarvestRecordRow> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM farming.harvest_records h WHERE h.company_id = $1 AND h.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(HarvestRecordRow::into_record).transpose()
    }

    async fn find_by_ticket(
        &self,
        company_id: Uuid,
        ticket_code: &str,
        ticket_id: Option<Uuid>,
        except: Uuid,
    ) -> Result<Option<HarvestRecord>, RepositoryError> {
        let row: Option<HarvestRecordRow> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM farming.harvest_records h
              WHERE h.company_id = $1 AND h.deleted_at IS NULL AND h.id <> $3
                AND (lower(btrim(h.ticket_code)) = lower(btrim($2)) OR h.ticket_id = $4)
              ORDER BY h.harvested_on DESC, h.created_at DESC, h.id DESC LIMIT 1"
        ))
        .bind(company_id)
        .bind(ticket_code)
        .bind(except)
        .bind(ticket_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(HarvestRecordRow::into_record).transpose()
    }

    async fn linked_to_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<HarvestRecord>, RepositoryError> {
        let rows: Vec<HarvestRecordRow> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM farming.harvest_records h
              WHERE h.company_id = $1 AND h.ticket_id = ANY($2) AND h.deleted_at IS NULL
              ORDER BY h.created_at, h.id"
        ))
        .bind(company_id)
        .bind(ticket_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(HarvestRecordRow::into_record)
            .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<HarvestRecord>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", filter!()))
            .bind(company_id)
            .bind(filter.planting_id)
            .bind(filter.field_id)
            .bind(filter.harvest_id)
            .bind(filter.property_id)
            .bind(filter.destination_id)
            .bind(filter.ticket_code.as_deref())
            .bind(filter.harvested_from)
            .bind(filter.harvested_to)
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<HarvestRecordRow> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            filter!(),
            " ORDER BY h.harvested_on DESC, h.created_at DESC, h.id DESC LIMIT $10 OFFSET $11"
        ))
        .bind(company_id)
        .bind(filter.planting_id)
        .bind(filter.field_id)
        .bind(filter.harvest_id)
        .bind(filter.property_id)
        .bind(filter.destination_id)
        .bind(filter.ticket_code.as_deref())
        .bind(filter.harvested_from)
        .bind(filter.harvested_to)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(HarvestRecordRow::into_record)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn totals(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, HarvestTotals>, RepositoryError> {
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT planting_id, sum(net_grams)::numeric::text, sum(final_grams)::numeric::text
             FROM farming.harvest_records
             WHERE company_id = $1 AND planting_id = ANY($2) AND deleted_at IS NULL
             GROUP BY planting_id",
        )
        .bind(company_id)
        .bind(planting_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(planting_id, net_grams, final_grams)| {
                Ok((
                    planting_id,
                    HarvestTotals {
                        net_grams: parse_sum(&net_grams)?,
                        final_grams: parse_sum(&final_grams)?,
                    },
                ))
            })
            .collect()
    }

    async fn in_use(&self, company_id: Uuid, planting_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM farming.harvest_records WHERE company_id = $1 AND planting_id = $2
             )",
        )
        .bind(company_id)
        .bind(planting_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn register(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, record.id()).await?;
        }
        let active: Option<Uuid> = sqlx::query_scalar(
            "SELECT pl.id FROM farming.plantings pl
             JOIN farming.fields f ON f.id = pl.field_id
             WHERE pl.id = $1 AND pl.company_id = $2
               AND pl.deleted_at IS NULL AND f.deleted_at IS NULL
             FOR SHARE",
        )
        .bind(record.planting_id())
        .bind(record.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if active.is_none() {
            return Err(conflict("plantings_active"));
        }
        sqlx::query(
            "INSERT INTO farming.harvest_records
               (id, company_id, planting_id, harvested_on, net_grams, final_grams,
                destination_id, ticket_code, notes, version, created_at, deleted_at,
                ticket_company_id, ticket_id, ticket_scale_code, ticket_weighed_on,
                ticket_net_grams, ticket_final_grams)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                     $18)",
        )
        .bind(record.id())
        .bind(record.company_id())
        .bind(record.planting_id())
        .bind(record.harvested_on())
        .bind(record.net_grams())
        .bind(record.final_grams())
        .bind(record.destination_id())
        .bind(record.ticket_code())
        .bind(record.notes())
        .bind(record.version())
        .bind(record.created_at())
        .bind(record.deleted_at())
        .bind(record.ticket().map(|ticket| ticket.company_id))
        .bind(record.ticket().map(|ticket| ticket.id))
        .bind(record.ticket().map(|ticket| ticket.code.as_str()))
        .bind(record.ticket().map(|ticket| ticket.weighed_on))
        .bind(record.ticket().map(|ticket| ticket.net_grams))
        .bind(record.ticket().map(|ticket| ticket.final_grams))
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE farming.harvest_records
             SET harvested_on = $4, net_grams = $5, final_grams = $6, destination_id = $7,
                 ticket_code = $8, notes = $9, deleted_at = $10, ticket_company_id = $11,
                 ticket_id = $12, ticket_scale_code = $13, ticket_weighed_on = $14,
                 ticket_net_grams = $15, ticket_final_grams = $16, version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $3 AND deleted_at IS NULL",
        )
        .bind(record.id())
        .bind(record.company_id())
        .bind(record.version())
        .bind(record.harvested_on())
        .bind(record.net_grams())
        .bind(record.final_grams())
        .bind(record.destination_id())
        .bind(record.ticket_code())
        .bind(record.notes())
        .bind(record.deleted_at())
        .bind(record.ticket().map(|ticket| ticket.company_id))
        .bind(record.ticket().map(|ticket| ticket.id))
        .bind(record.ticket().map(|ticket| ticket.code.as_str()))
        .bind(record.ticket().map(|ticket| ticket.weighed_on))
        .bind(record.ticket().map(|ticket| ticket.net_grams))
        .bind(record.ticket().map(|ticket| ticket.final_grams))
        .execute(&mut *tx)
        .await?;
        expect_one(updated.rows_affected(), "harvest_records")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query(
            "DELETE FROM farming.harvest_records WHERE id = $1 AND company_id = $2 AND version = $3",
        )
        .bind(record.id())
        .bind(record.company_id())
        .bind(record.version())
        .execute(&mut *tx)
        .await?;
        expect_one(deleted.rows_affected(), "harvest_records")?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
