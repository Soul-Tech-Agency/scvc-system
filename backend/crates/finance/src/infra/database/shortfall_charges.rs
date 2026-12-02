use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::corrupt;
use super::service_contract_repository::WAIVER_AMOUNTS;
use crate::application::repositories::traits::service_contract_repository::{
    ServiceChanges, ShortfallChargeFilter, WAIVER_LEVELING_CHANGED, WaiverAmounts, WaiverGuard,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::waiver_shortfall_charge::{
    LevelingSubject, ShortfallReduction, WaiverContract, WaiverShortfallCharge,
    WaiverShortfallChargeRecord,
};

const CHARGE_COLUMNS: &str = "id, company_id, service_contract_id, partner_id, product_id,
     quantity, original_quantity, origin, ticket_id, fee_per_sack, status, due_on, decided_by,
     decided_at, reason, title_id, cancel_cause, cancel_ticket_id, cancel_withdrawal_id,
     cancel_movement_id, created_by, version, created_at";

#[derive(FromRow)]
struct ChargeRow {
    id: Uuid,
    company_id: Uuid,
    service_contract_id: Uuid,
    partner_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    original_quantity: i64,
    origin: String,
    ticket_id: Uuid,
    fee_per_sack: Option<i64>,
    status: String,
    due_on: Option<NaiveDate>,
    decided_by: Option<Uuid>,
    decided_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    title_id: Option<Uuid>,
    cancel_cause: Option<String>,
    cancel_ticket_id: Option<Uuid>,
    cancel_withdrawal_id: Option<Uuid>,
    cancel_movement_id: Option<Uuid>,
    created_by: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

impl ChargeRow {
    fn into_charge(self) -> Result<WaiverShortfallCharge, RepositoryError> {
        let cancel = match self.cancel_cause {
            Some(cause) => Some(LevelingSubject {
                cause: cause.parse().map_err(corrupt)?,
                ticket_id: self.cancel_ticket_id,
                withdrawal_id: self.cancel_withdrawal_id,
                movement_id: self.cancel_movement_id,
            }),
            None => None,
        };
        Ok(WaiverShortfallCharge::restore(
            WaiverShortfallChargeRecord {
                id: self.id,
                contract: WaiverContract {
                    company_id: self.company_id,
                    service_contract_id: self.service_contract_id,
                    partner_id: self.partner_id,
                    product_id: self.product_id,
                },
                quantity: self.quantity,
                original_quantity: self.original_quantity,
                origin: self.origin.parse().map_err(corrupt)?,
                ticket_id: self.ticket_id,
                fee_per_sack: self.fee_per_sack,
                status: self.status.parse().map_err(corrupt)?,
                due_on: self.due_on,
                decided_by: self.decided_by,
                decided_at: self.decided_at,
                reason: self.reason,
                title_id: self.title_id,
                cancel,
                created_by: self.created_by,
                version: self.version,
                created_at: self.created_at,
            },
        ))
    }
}

pub async fn load(
    conn: &mut PgConnection,
    company_id: Uuid,
    contract_ids: Option<&[Uuid]>,
    ids: &[Uuid],
) -> Result<Vec<WaiverShortfallCharge>, RepositoryError> {
    let (column, values) = match contract_ids {
        Some(contract_ids) => ("service_contract_id", contract_ids),
        None => ("id", ids),
    };
    if values.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<ChargeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {CHARGE_COLUMNS} FROM finance.waiver_shortfall_charges
         WHERE company_id = $1 AND {column} = ANY($2)
         ORDER BY created_at DESC, id DESC"
    )))
    .bind(company_id)
    .bind(values)
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter().map(ChargeRow::into_charge).collect()
}

const CHARGE_FILTER: &str = "FROM finance.waiver_shortfall_charges
     WHERE company_id = $1 AND ($2::text IS NULL OR status = $2)
       AND ($3::uuid IS NULL OR service_contract_id = $3)
       AND ($4::uuid IS NULL OR partner_id = $4)";

pub async fn list(
    conn: &mut PgConnection,
    company_id: Uuid,
    filter: &ShortfallChargeFilter,
    page: &PageRequest,
) -> Result<Page<WaiverShortfallCharge>, RepositoryError> {
    let status = filter.status.map(|status| status.as_str());
    let rows: Vec<ChargeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {CHARGE_COLUMNS} {CHARGE_FILTER}
         ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6"
    )))
    .bind(company_id)
    .bind(status)
    .bind(filter.service_contract_id)
    .bind(filter.partner_id)
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(&mut *conn)
    .await?;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) {CHARGE_FILTER}"
    )))
    .bind(company_id)
    .bind(status)
    .bind(filter.service_contract_id)
    .bind(filter.partner_id)
    .fetch_one(&mut *conn)
    .await?;
    let items = rows
        .into_iter()
        .map(ChargeRow::into_charge)
        .collect::<Result<_, _>>()?;
    Ok(Page { items, total })
}

#[derive(FromRow)]
struct ReductionRow {
    id: Uuid,
    company_id: Uuid,
    charge_id: Uuid,
    quantity_before: i64,
    quantity_after: i64,
    cause: String,
    ticket_id: Option<Uuid>,
    withdrawal_id: Option<Uuid>,
    movement_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
}

pub async fn reductions(
    conn: &mut PgConnection,
    company_id: Uuid,
    charge_ids: &[Uuid],
) -> Result<Vec<ShortfallReduction>, RepositoryError> {
    if charge_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<ReductionRow> = sqlx::query_as(
        "SELECT id, company_id, charge_id, quantity_before, quantity_after, cause, ticket_id,
                withdrawal_id, movement_id, created_at, created_by
         FROM finance.waiver_shortfall_charge_reductions
         WHERE company_id = $1 AND charge_id = ANY($2)
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .bind(charge_ids)
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(ShortfallReduction {
                id: row.id,
                company_id: row.company_id,
                charge_id: row.charge_id,
                quantity_before: row.quantity_before,
                quantity_after: row.quantity_after,
                cause: row.cause.parse().map_err(corrupt)?,
                ticket_id: row.ticket_id,
                withdrawal_id: row.withdrawal_id,
                movement_id: row.movement_id,
                created_at: row.created_at,
                created_by: row.created_by,
            })
        })
        .collect()
}

pub async fn amounts(
    conn: &mut PgConnection,
    company_id: Uuid,
    contract_ids: &[Uuid],
) -> Result<HashMap<Uuid, WaiverAmounts>, RepositoryError> {
    if contract_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id, {WAIVER_AMOUNTS} FROM finance.service_contracts c
         WHERE c.company_id = $1 AND c.id = ANY($2)"
    )))
    .bind(company_id)
    .bind(contract_ids)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, measured, waived)| (id, WaiverAmounts { measured, waived }))
        .collect())
}

pub async fn check_guards(
    conn: &mut PgConnection,
    guards: &[WaiverGuard],
) -> Result<(), RepositoryError> {
    for guard in guards {
        let now = amounts(conn, guard.company_id, &[guard.service_contract_id]).await?;
        if now.get(&guard.service_contract_id) != Some(&guard.amounts) {
            return Err(RepositoryError::Conflict(
                WAIVER_LEVELING_CHANGED.to_string(),
            ));
        }
    }
    Ok(())
}

async fn insert_charge(
    conn: &mut PgConnection,
    charge: &WaiverShortfallCharge,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.waiver_shortfall_charges
           (id, company_id, service_contract_id, partner_id, product_id, quantity,
            original_quantity, origin, ticket_id, fee_per_sack, status, created_by, version,
            created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(charge.id())
    .bind(charge.company_id())
    .bind(charge.service_contract_id())
    .bind(charge.partner_id())
    .bind(charge.product_id())
    .bind(charge.quantity())
    .bind(charge.original_quantity())
    .bind(charge.origin().as_str())
    .bind(charge.ticket_id())
    .bind(charge.fee_per_sack())
    .bind(charge.status().as_str())
    .bind(charge.created_by())
    .bind(charge.version())
    .bind(charge.created_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn update_charge(
    conn: &mut PgConnection,
    charge: &WaiverShortfallCharge,
) -> Result<(), RepositoryError> {
    let cancel = charge.cancel_subject();
    let updated = sqlx::query(
        "UPDATE finance.waiver_shortfall_charges
         SET quantity = $4, fee_per_sack = $5, status = $6, due_on = $7, decided_by = $8,
             decided_at = $9, reason = $10, title_id = $11, cancel_cause = $12,
             cancel_ticket_id = $13, cancel_withdrawal_id = $14, cancel_movement_id = $15,
             version = $16
         WHERE id = $1 AND company_id = $2 AND version = $3 AND status = 'pending'",
    )
    .bind(charge.id())
    .bind(charge.company_id())
    .bind(charge.stored_version())
    .bind(charge.quantity())
    .bind(charge.fee_per_sack())
    .bind(charge.status().as_str())
    .bind(charge.due_on())
    .bind(charge.decided_by())
    .bind(charge.decided_at())
    .bind(charge.reason())
    .bind(charge.title_id())
    .bind(cancel.map(|subject| subject.cause.as_str()))
    .bind(cancel.and_then(|subject| subject.ticket_id))
    .bind(cancel.and_then(|subject| subject.withdrawal_id))
    .bind(cancel.and_then(|subject| subject.movement_id))
    .bind(charge.version())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(RepositoryError::Conflict(
            WAIVER_LEVELING_CHANGED.to_string(),
        ));
    }
    Ok(())
}

async fn insert_reduction(
    conn: &mut PgConnection,
    reduction: &ShortfallReduction,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.waiver_shortfall_charge_reductions
           (id, company_id, charge_id, quantity_before, quantity_after, cause, ticket_id,
            withdrawal_id, movement_id, created_at, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(reduction.id)
    .bind(reduction.company_id)
    .bind(reduction.charge_id)
    .bind(reduction.quantity_before)
    .bind(reduction.quantity_after)
    .bind(reduction.cause.as_str())
    .bind(reduction.ticket_id)
    .bind(reduction.withdrawal_id)
    .bind(reduction.movement_id)
    .bind(reduction.created_at)
    .bind(reduction.created_by)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The charges and their reductions, written after the titles an approval creates.
pub async fn write(
    conn: &mut PgConnection,
    changes: &ServiceChanges,
) -> Result<(), RepositoryError> {
    for change in &changes.shortfall_charges {
        match change {
            Stored::New(charge) => insert_charge(conn, charge).await?,
            Stored::Changed(charge) => update_charge(conn, charge).await?,
        }
    }
    for reduction in &changes.shortfall_reductions {
        insert_reduction(conn, reduction).await?;
    }
    Ok(())
}
