use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use crate::application::repositories::traits::contract_repository::{
    AdvanceEntry, AdvanceMoveLine, ContractAdvanceLine,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::contract_advance::{
    AdvanceMoveTarget, AdvanceReversal, ContractAdvance, ContractAdvanceMove,
};
use crate::enterprise::entities::offset::FORGOTTEN_REASON;
use crate::enterprise::entities::transaction::Transaction;

/// Whether the partner `$2` is, or was, in the contract `c`: `ContractRepository::people`.
macro_rules! is_in_contract {
    () => {
        "(c.partner_id = $2 OR $2 = ANY(c.former_partner_ids)
          OR EXISTS (SELECT 1 FROM finance.contract_buyers b
                     WHERE b.contract_id = c.id AND b.partner_id = $2)
          OR EXISTS (SELECT 1 FROM finance.brokerages k
                     WHERE k.contract_id = c.id AND k.broker_id = $2))"
    };
}
pub(super) use is_in_contract;

#[derive(sqlx::FromRow)]
struct AdvanceRow {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    transaction_id: Uuid,
    amount: i64,
    linked: bool,
    notes: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
    paid_on: NaiveDate,
    account_id: Uuid,
}

#[derive(sqlx::FromRow)]
struct MoveRow {
    id: Uuid,
    company_id: Uuid,
    contract_advance_id: Uuid,
    offset_id: Option<Uuid>,
    transaction_id: Option<Uuid>,
    amount: i64,
    moved_on: NaiveDate,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
    title_id: Option<Uuid>,
    load_on: Option<NaiveDate>,
    fixation: bool,
    account_id: Option<Uuid>,
}

fn reversal(
    by: Option<Uuid>,
    at: Option<DateTime<Utc>>,
    reason: Option<String>,
) -> Option<AdvanceReversal> {
    Some(AdvanceReversal {
        by: by?,
        at: at?,
        reason: reason?,
    })
}

impl From<AdvanceRow> for ContractAdvanceLine {
    fn from(row: AdvanceRow) -> Self {
        Self {
            advance: ContractAdvance {
                id: row.id,
                company_id: row.company_id,
                contract_id: row.contract_id,
                transaction_id: row.transaction_id,
                amount: row.amount,
                linked: row.linked,
                notes: row.notes,
                created_by: row.created_by,
                created_at: row.created_at,
                reversed: reversal(row.reversed_by, row.reversed_at, row.reversal_reason),
            },
            paid_on: row.paid_on,
            account_id: row.account_id,
            moves: Vec::new(),
        }
    }
}

impl MoveRow {
    fn into_line(self) -> Result<AdvanceMoveLine, RepositoryError> {
        let target = match (self.offset_id, self.transaction_id) {
            (Some(offset_id), None) => AdvanceMoveTarget::Deduction { offset_id },
            (None, Some(transaction_id)) => AdvanceMoveTarget::Return { transaction_id },
            _ => {
                return Err(RepositoryError::Unexpected(
                    "a contract advance's move has no single target".into(),
                ));
            }
        };
        Ok(AdvanceMoveLine {
            entry: ContractAdvanceMove {
                id: self.id,
                company_id: self.company_id,
                advance_id: self.contract_advance_id,
                target,
                amount: self.amount,
                moved_on: self.moved_on,
                created_by: self.created_by,
                created_at: self.created_at,
                reversed: reversal(self.reversed_by, self.reversed_at, self.reversal_reason),
            },
            title_id: self.title_id,
            load_on: self.load_on,
            fixation: self.fixation,
            account_id: self.account_id,
        })
    }
}

/// Locks the entry an advance links, still as it was read. It is then written as it is, for a new
/// version, so whoever is removing or changing it at the same time gets the conflict, or this one
/// does.
pub(super) async fn hold_linked_entry(
    conn: &mut PgConnection,
    entry: &Transaction,
) -> Result<(), RepositoryError> {
    let held = sqlx::query(
        "SELECT t.id FROM finance.transactions t
         WHERE t.id = $1 AND t.company_id = $2 AND t.deleted_at IS NULL AND t.origin = 'manual'
           AND t.version = $3
           AND EXISTS (SELECT 1 FROM finance.accounts a
                       WHERE a.id = t.account_id AND a.company_id = t.company_id
                         AND a.kind <> 'card')
           AND NOT EXISTS (SELECT 1 FROM finance.contract_advance_moves m
                           WHERE m.company_id = t.company_id AND m.transaction_id = t.id
                             AND m.reversed_at IS NULL)
         FOR UPDATE OF t",
    )
    .bind(entry.id())
    .bind(entry.company_id())
    .bind(entry.version())
    .fetch_optional(conn)
    .await?;
    match held {
        Some(_) => Ok(()),
        None => Err(conflict("transactions")),
    }
}

/// A reversal runs under the advance's lock and reads its moves after it, so nothing is taken from
/// an advance that is being reversed.
pub(super) async fn write(
    conn: &mut PgConnection,
    changes: &[Stored<ContractAdvance>],
) -> Result<(), RepositoryError> {
    for change in changes {
        match change {
            Stored::New(advance) => {
                sqlx::query(
                    "INSERT INTO finance.contract_advances
                       (id, company_id, contract_id, transaction_id, amount, linked, notes,
                        created_by, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                )
                .bind(advance.id)
                .bind(advance.company_id)
                .bind(advance.contract_id)
                .bind(advance.transaction_id)
                .bind(advance.amount)
                .bind(advance.linked)
                .bind(&advance.notes)
                .bind(advance.created_by)
                .bind(advance.created_at)
                .execute(&mut *conn)
                .await?;
            }
            Stored::Changed(advance) => {
                let reversed = advance
                    .reversed
                    .as_ref()
                    .ok_or_else(|| conflict("contract_advances"))?;
                let live: Option<bool> = sqlx::query_scalar(
                    "SELECT reversed_at IS NULL FROM finance.contract_advances
                     WHERE id = $1 AND company_id = $2 FOR UPDATE",
                )
                .bind(advance.id)
                .bind(advance.company_id)
                .fetch_optional(&mut *conn)
                .await?;
                let used: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM finance.contract_advance_moves
                      WHERE contract_advance_id = $1 AND company_id = $2 AND reversed_at IS NULL)",
                )
                .bind(advance.id)
                .bind(advance.company_id)
                .fetch_one(&mut *conn)
                .await?;
                if live != Some(true) || used {
                    return Err(conflict("contract_advances"));
                }
                sqlx::query(
                    "UPDATE finance.contract_advances
                     SET reversed_by = $3, reversed_at = $4, reversal_reason = $5
                     WHERE id = $1 AND company_id = $2",
                )
                .bind(advance.id)
                .bind(advance.company_id)
                .bind(reversed.by)
                .bind(reversed.at)
                .bind(&reversed.reason)
                .execute(&mut *conn)
                .await?;
            }
        }
    }
    Ok(())
}

/// The partner was forgotten: what was typed on the advances of the contracts he is or was in goes
/// with him, and why one of them was removed or opened again.
pub(super) async fn forget_texts(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(concat!(
        "WITH theirs AS (
           UPDATE finance.contract_advances a
           SET notes = NULL,
               reversal_reason = CASE WHEN a.reversal_reason IS NOT NULL THEN $3 END
           FROM finance.contracts c
           WHERE c.id = a.contract_id AND c.company_id = a.company_id
             AND c.company_id = $1 AND ",
        is_in_contract!(),
        "
           RETURNING a.id
         )
         UPDATE finance.contract_advance_moves m SET reversal_reason = $3
         FROM theirs
         WHERE m.contract_advance_id = theirs.id AND m.company_id = $1
           AND m.reversed_at IS NOT NULL",
    ))
    .bind(company_id)
    .bind(partner_id)
    .bind(FORGOTTEN_REASON)
    .execute(&mut *conn)
    .await?;
    sqlx::query(concat!(
        "UPDATE finance.contracts c
         SET removal_reason = CASE WHEN c.removal_reason IS NOT NULL THEN $3 END,
             reopen_reason = CASE WHEN c.reopen_reason IS NOT NULL THEN $3 END
         WHERE c.company_id = $1
           AND (c.removal_reason IS NOT NULL OR c.reopen_reason IS NOT NULL)
           AND ",
        is_in_contract!(),
    ))
    .bind(company_id)
    .bind(partner_id)
    .bind(FORGOTTEN_REASON)
    .execute(conn)
    .await?;
    Ok(())
}

/// Under the advance's lock, read again after it: nothing is taken from an advance reversed
/// meanwhile, and two at once never take more than its amount.
pub(super) async fn write_moves(
    conn: &mut PgConnection,
    changes: &[Stored<ContractAdvanceMove>],
) -> Result<(), RepositoryError> {
    let mut changes: Vec<_> = changes.iter().collect();
    changes.sort_by_key(|change| change.entity().advance_id);
    for change in changes {
        let entry = change.entity();
        let amount: Option<i64> = sqlx::query_scalar(
            "SELECT amount FROM finance.contract_advances
             WHERE id = $1 AND company_id = $2 AND reversed_at IS NULL FOR UPDATE",
        )
        .bind(entry.advance_id)
        .bind(entry.company_id)
        .fetch_optional(&mut *conn)
        .await?;
        let amount = amount.ok_or_else(|| conflict("contract_advances"))?;
        match change {
            Stored::New(entry) => {
                let taken: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(amount), 0)::bigint FROM finance.contract_advance_moves
                     WHERE company_id = $1 AND contract_advance_id = $2 AND reversed_at IS NULL",
                )
                .bind(entry.company_id)
                .bind(entry.advance_id)
                .fetch_one(&mut *conn)
                .await?;
                if taken + entry.amount > amount {
                    return Err(conflict("contract_advances"));
                }
                let (offset_id, transaction_id) = match entry.target {
                    AdvanceMoveTarget::Deduction { offset_id } => (Some(offset_id), None),
                    AdvanceMoveTarget::Return { transaction_id } => (None, Some(transaction_id)),
                };
                sqlx::query(
                    "INSERT INTO finance.contract_advance_moves
                       (id, company_id, contract_advance_id, offset_id, transaction_id, amount,
                        moved_on, created_by, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                )
                .bind(entry.id)
                .bind(entry.company_id)
                .bind(entry.advance_id)
                .bind(offset_id)
                .bind(transaction_id)
                .bind(entry.amount)
                .bind(entry.moved_on)
                .bind(entry.created_by)
                .bind(entry.created_at)
                .execute(&mut *conn)
                .await?;
            }
            Stored::Changed(entry) => {
                let reversed = entry
                    .reversed
                    .as_ref()
                    .ok_or_else(|| conflict("contract_advances"))?;
                let updated = sqlx::query(
                    "UPDATE finance.contract_advance_moves
                     SET reversed_by = $3, reversed_at = $4, reversal_reason = $5
                     WHERE id = $1 AND company_id = $2 AND reversed_at IS NULL",
                )
                .bind(entry.id)
                .bind(entry.company_id)
                .bind(reversed.by)
                .bind(reversed.at)
                .bind(&reversed.reason)
                .execute(&mut *conn)
                .await?;
                if updated.rows_affected() == 0 {
                    return Err(conflict("contract_advances"));
                }
            }
        }
    }
    Ok(())
}

/// The advances of these contracts, or the one asked, each with what was done with it.
pub(super) async fn find(
    pool: &PgPool,
    company_id: Uuid,
    contract_ids: &[Uuid],
    id: Option<Uuid>,
) -> Result<Vec<ContractAdvanceLine>, RepositoryError> {
    let mut lines: Vec<ContractAdvanceLine> = sqlx::query_as::<_, AdvanceRow>(
        "SELECT a.id, a.company_id, a.contract_id, a.transaction_id, a.amount, a.linked, a.notes,
                a.created_by, a.created_at, a.reversed_by, a.reversed_at, a.reversal_reason,
                t.occurred_on AS paid_on, t.account_id
         FROM finance.contract_advances a
         JOIN finance.transactions t ON t.id = a.transaction_id AND t.company_id = a.company_id
         WHERE a.company_id = $1 AND (a.contract_id = ANY($2) OR a.id = $3)
         ORDER BY t.occurred_on, a.created_at, a.id",
    )
    .bind(company_id)
    .bind(contract_ids)
    .bind(id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(ContractAdvanceLine::from)
    .collect();
    if lines.is_empty() {
        return Ok(lines);
    }
    let ids: Vec<Uuid> = lines.iter().map(|line| line.advance.id).collect();
    let rows = sqlx::query_as::<_, MoveRow>(
        "SELECT m.id, m.company_id, m.contract_advance_id, m.offset_id, m.transaction_id, m.amount,
                m.moved_on, m.created_by, m.created_at, m.reversed_by, m.reversed_at,
                m.reversal_reason, s.title_id,
                COALESCE(p.purchased_on, l.sold_on, f.fixed_on) AS load_on,
                COALESCE(b.origin = 'fixation', false) AS fixation, t.account_id
         FROM finance.contract_advance_moves m
         LEFT JOIN LATERAL (
           SELECT s.title_id FROM finance.settlements s
           WHERE s.offset_id = m.offset_id AND s.company_id = m.company_id LIMIT 1) s ON true
         LEFT JOIN finance.titles b ON b.id = s.title_id AND b.company_id = m.company_id
         LEFT JOIN finance.purchases p
           ON b.origin = 'purchase' AND p.id = b.origin_id AND p.company_id = m.company_id
         LEFT JOIN finance.sale_allocations a
           ON b.origin = 'sale_allocation' AND a.id = b.origin_id
         LEFT JOIN finance.sales l
           ON b.origin IN ('sale', 'sale_allocation')
          AND l.id = COALESCE(a.sale_id, b.origin_id) AND l.company_id = m.company_id
         LEFT JOIN finance.fixations f
           ON b.origin = 'fixation' AND f.id = b.origin_id AND f.company_id = m.company_id
         LEFT JOIN finance.transactions t
           ON t.id = m.transaction_id AND t.company_id = m.company_id
         WHERE m.company_id = $1 AND m.contract_advance_id = ANY($2)
         ORDER BY m.moved_on, m.created_at, m.id",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let mut moves: HashMap<Uuid, Vec<AdvanceMoveLine>> = HashMap::new();
    for row in rows {
        let line = row.into_line()?;
        moves.entry(line.entry.advance_id).or_default().push(line);
    }
    for line in &mut lines {
        line.moves = moves.remove(&line.advance.id).unwrap_or_default();
    }
    Ok(lines)
}

pub(super) async fn of_transaction(
    pool: &PgPool,
    company_id: Uuid,
    transaction_id: Uuid,
) -> Result<Option<AdvanceEntry>, RepositoryError> {
    let found: Option<(bool, bool)> = sqlx::query_as(
        "SELECT linked, false FROM finance.contract_advances
         WHERE company_id = $1 AND transaction_id = $2 AND reversed_at IS NULL
         UNION ALL
         SELECT false, true FROM finance.contract_advance_moves
         WHERE company_id = $1 AND transaction_id = $2 AND reversed_at IS NULL",
    )
    .bind(company_id)
    .bind(transaction_id)
    .fetch_optional(pool)
    .await?;
    Ok(found.map(|found| match found {
        (_, true) => AdvanceEntry::Returned,
        (true, false) => AdvanceEntry::Linked,
        (false, false) => AdvanceEntry::Registered,
    }))
}
