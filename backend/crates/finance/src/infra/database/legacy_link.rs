//! ADR 0037 R2 8.1: which allocation each receivable and commission from before the split belongs
//! to, and the insert of those links. Never run by a deploy: `app` runs it by an explicit command,
//! for the exact list the user approved. Only `sale_allocation_legacy_links` is written.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use shared_kernel::export::{CsvField, CsvWriter};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

const LINK: &str = "link";
const REFUSING: [&str; 2] = ["contract_mismatch", "both_origins"];

/// Every row under `origin = 'sale'` with what happens to it, and every sale of a contract with no
/// money at all. A row reversed by a change of the sale, not by its undoing, belonged to a part
/// that is no longer the current allocation.
const LEGACY_MONEY: &str = "
WITH money AS (
  SELECT 'title' AS kind, t.id, t.company_id, t.origin_id AS sale_id,
         (SELECT SUM(i.amount)::bigint FROM finance.installments i WHERE i.title_id = t.id) AS amount,
         (SELECT SUM(i.settled)::bigint FROM finance.installments i WHERE i.title_id = t.id) AS settled,
         CASE WHEN t.deleted_at IS NOT NULL THEN 'removed'
              WHEN t.reversed_by_offset_id IS NOT NULL THEN 'reversed'
              ELSE 'active' END AS state,
         o.reason_code, NULL::uuid AS contract_id
  FROM finance.titles t
  LEFT JOIN finance.offsets o ON o.id = t.reversed_by_offset_id
  WHERE t.origin = 'sale'
  UNION ALL
  SELECT 'commission', c.id, c.company_id, c.origin_id, c.value, NULL::bigint,
         CASE WHEN c.status IN ('canceled', 'reversed') THEN c.status ELSE 'active' END,
         r.reason_code, b.contract_id
  FROM finance.commissions c
  JOIN finance.brokerages b ON b.id = c.brokerage_id
  LEFT JOIN finance.commission_reversals r ON r.commission_id = c.id
  WHERE c.origin = 'sale'
  UNION ALL
  SELECT 'sale', s.id, s.company_id, s.id, NULL::bigint, NULL::bigint, 'none', NULL::text, NULL::uuid
  FROM finance.sales s
  WHERE (s.contract_id IS NOT NULL
         OR EXISTS (SELECT 1 FROM finance.sale_allocations a
                     WHERE a.sale_id = s.id AND a.ended_at IS NULL))
    AND NOT EXISTS (SELECT 1 FROM finance.titles t
                     WHERE t.origin = 'sale' AND t.origin_id = s.id)
    AND NOT EXISTS (SELECT 1 FROM finance.commissions c
                     WHERE c.origin = 'sale' AND c.origin_id = s.id)
), placed AS (
  SELECT m.kind, m.id, m.company_id, m.sale_id, m.amount, m.settled, m.state,
         s.sold_on, s.quantity, k.number AS contract_number, w.id AS allocation_id,
         CASE
           WHEN s.id IS NULL THEN 'sale_missing'
           WHEN w.contract_id IS DISTINCT FROM s.contract_id THEN 'contract_mismatch'
           WHEN m.kind = 'sale' THEN
             CASE WHEN EXISTS (SELECT 1 FROM finance.sale_allocations a
                                JOIN finance.titles t
                                  ON t.origin = 'sale_allocation' AND t.origin_id = a.id
                               WHERE a.sale_id = s.id)
                    OR EXISTS (SELECT 1 FROM finance.sale_allocations a
                                JOIN finance.commissions c
                                  ON c.origin = 'sale_allocation' AND c.origin_id = a.id
                               WHERE a.sale_id = s.id)
                  THEN NULL
                  WHEN s.status = 'canceled' THEN 'sale_canceled'
                  ELSE 'no_money' END
           WHEN EXISTS (SELECT 1 FROM finance.sale_allocation_legacy_links l
                         WHERE l.title_id = m.id OR l.commission_id = m.id) THEN 'linked'
           WHEN m.state = 'removed' THEN 'removed'
           WHEN m.state = 'canceled' THEN 'commission_canceled'
           WHEN w.id IS NULL THEN
             CASE WHEN EXISTS (SELECT 1 FROM finance.sale_allocations a
                                WHERE a.sale_id = s.id AND a.ended_at IS NULL)
                  THEN 'split' ELSE 'no_contract' END
           WHEN m.contract_id <> w.contract_id THEN 'other_contract'
           WHEN m.state = 'reversed'
                AND COALESCE(m.reason_code, '') NOT IN ('ticket_reversed', 'sale_canceled')
             THEN 'reversed_before'
           WHEN m.state = 'active' AND m.kind = 'title'
                AND EXISTS (SELECT 1 FROM finance.titles t
                             WHERE t.origin = 'sale_allocation' AND t.origin_id = w.id
                               AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL)
             THEN 'both_origins'
           WHEN m.state = 'active' AND m.kind = 'commission'
                AND EXISTS (SELECT 1 FROM finance.commissions c
                             WHERE c.origin = 'sale_allocation' AND c.origin_id = w.id
                               AND c.status NOT IN ('canceled', 'reversed'))
             THEN 'both_origins'
           ELSE 'link'
         END AS outcome
  FROM money m
  LEFT JOIN finance.sales s ON s.id = m.sale_id AND s.company_id = m.company_id
  LEFT JOIN finance.sale_allocations w
    ON w.sale_id = s.id AND w.ended_at IS NULL AND w.quantity = s.quantity
  LEFT JOIN finance.contracts k ON k.id = COALESCE(w.contract_id, s.contract_id)
)
SELECT kind, id, company_id, sale_id, amount, settled, state, sold_on, quantity, contract_number,
       allocation_id, outcome
FROM placed WHERE outcome IS NOT NULL
ORDER BY company_id, sale_id, kind, id";

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
struct LegacyMoney {
    kind: String,
    id: Uuid,
    company_id: Uuid,
    sale_id: Option<Uuid>,
    amount: Option<i64>,
    settled: Option<i64>,
    state: String,
    sold_on: Option<NaiveDate>,
    quantity: Option<i64>,
    contract_number: Option<String>,
    allocation_id: Option<Uuid>,
    outcome: String,
}

impl LegacyMoney {
    fn id_of(&self, kind: &str) -> Option<Uuid> {
        (self.kind == kind).then_some(self.id)
    }
}

pub struct LegacyLinkReport {
    rows: Vec<LegacyMoney>,
    read_in: Duration,
}

pub struct LegacyLinkRun {
    pub outcome: LegacyLinking,
    /// How long the sales' writes were held back.
    pub locked_for: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacyLinking {
    Linked(usize),
    NothingToLink,
    /// Rows that contradict each other: nothing is linked until they are corrected.
    Refused(usize),
    /// The report is not the approved one any more.
    ListChanged,
}

fn kind_text(kind: &str) -> &'static str {
    match kind {
        "title" => "Conta a receber",
        "commission" => "Comissão",
        _ => "Venda",
    }
}

fn state_text(state: &str) -> &'static str {
    match state {
        "active" => "Ativa",
        "reversed" => "Estornada",
        "canceled" => "Cancelada",
        "removed" => "Excluída",
        _ => "",
    }
}

fn outcome_text(outcome: &str) -> &'static str {
    match outcome {
        LINK => "Será ligada à parte da venda neste contrato",
        "linked" => "Já está ligada",
        "sale_missing" => "A venda desta conta não foi encontrada nesta empresa",
        "contract_mismatch" => "O contrato da venda não é o da parte inteira dela: corrigir antes",
        "both_origins" => "A parte já tem outra conta ou comissão ativa: corrigir antes",
        "no_money" => {
            "Venda em contrato sem conta nem comissão própria: a conta é da fixação, ou falta o preço"
        }
        "sale_canceled" => "A venda foi cancelada e não tem conta nem comissão",
        "removed" => "A conta foi excluída",
        "commission_canceled" => "A comissão foi cancelada: não há valor para ligar",
        "split" => "A venda está dividida entre contratos ou tem parte sem contrato",
        "no_contract" => "A venda não está em nenhum contrato",
        "other_contract" => "A comissão é de um contrato em que a venda não está mais",
        "reversed_before" => "Foi estornada por uma mudança na venda, antes da divisão atual",
        _ => "Motivo desconhecido",
    }
}

impl LegacyLinkReport {
    fn to_link(&self) -> impl Iterator<Item = &LegacyMoney> {
        self.rows.iter().filter(|row| row.outcome == LINK)
    }

    fn refusing(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| REFUSING.contains(&row.outcome.as_str()))
            .count()
    }

    /// Names the whole report, each field of each row in the query's fixed order, linked or not: the
    /// user approves this code, and any change after it refuses the run.
    pub fn code(&self) -> String {
        let digest: [u8; 32] = Sha256::digest(format!("{:?}", self.rows)).into();
        hex::encode(digest)
    }

    /// How many rows have each outcome.
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for row in &self.rows {
            *counts.entry(outcome_text(&row.outcome)).or_default() += 1;
        }
        counts
    }

    pub fn read_in(&self) -> Duration {
        self.read_in
    }

    pub fn csv(&self) -> Result<Vec<u8>, DomainError> {
        let mut csv = CsvWriter::new([
            "resultado",
            "motivo",
            "empresa",
            "venda",
            "data_da_venda",
            "quantidade_kg",
            "contrato",
            "tipo",
            "id",
            "valor",
            "pago",
            "situacao",
        ]);
        for row in &self.rows {
            csv.row([
                CsvField::text(match row.outcome.as_str() {
                    LINK => "Ligar",
                    "linked" => "Já ligada",
                    _ => "Não ligar",
                }),
                CsvField::text(outcome_text(&row.outcome)),
                CsvField::uuid(row.company_id),
                row.sale_id.map(CsvField::uuid).unwrap_or_default(),
                row.sold_on.map(CsvField::date).unwrap_or_default(),
                row.quantity
                    .map(|grams| CsvField::quantity(grams, 3))
                    .unwrap_or_default(),
                CsvField::text(row.contract_number.as_deref().unwrap_or_default()),
                CsvField::text(kind_text(&row.kind)),
                CsvField::uuid(row.id),
                row.amount.map(CsvField::money).unwrap_or_default(),
                row.settled.map(CsvField::money).unwrap_or_default(),
                CsvField::text(state_text(&row.state)),
            ]);
        }
        let (_, bytes) = csv.finish("vinculos.csv")?.into_parts();
        Ok(bytes)
    }
}

async fn read(conn: &mut PgConnection) -> Result<LegacyLinkReport, sqlx::Error> {
    let started = Instant::now();
    let rows = sqlx::query_as::<_, LegacyMoney>(LEGACY_MONEY)
        .fetch_all(conn)
        .await?;
    Ok(LegacyLinkReport {
        rows,
        read_in: started.elapsed(),
    })
}

pub async fn legacy_link_report(pool: &PgPool) -> Result<LegacyLinkReport, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let report = read(&mut tx).await?;
    tx.rollback().await?;
    Ok(report)
}

/// Links the approved list, or, in a rehearsal, does the same under the same lock and undoes it.
///
/// Every change of an allocation also writes its sale, so holding the sales' writes back keeps the
/// list true until the commit; the lock also refuses itself, so a second run waits for the first.
/// The limits keep a sale waiting far below the 30 seconds its event or request has, and undo
/// everything when one is passed.
pub async fn link_legacy_money(
    pool: &PgPool,
    approved_code: &str,
    rehearsal: bool,
) -> Result<LegacyLinkRun, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "SET LOCAL lock_timeout = '3s';
         SET LOCAL statement_timeout = '5s';
         SET LOCAL idle_in_transaction_session_timeout = '5s';
         LOCK TABLE finance.sales IN SHARE ROW EXCLUSIVE MODE;",
    )
    .execute(&mut *tx)
    .await?;
    let locked = Instant::now();
    let outcome = link(&mut tx, approved_code).await?;
    if rehearsal {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
    }
    Ok(LegacyLinkRun {
        outcome,
        locked_for: locked.elapsed(),
    })
}

async fn link(conn: &mut PgConnection, approved_code: &str) -> Result<LegacyLinking, sqlx::Error> {
    let report = read(&mut *conn).await?;
    let refusing = report.refusing();
    if refusing > 0 {
        return Ok(LegacyLinking::Refused(refusing));
    }
    let rows: Vec<&LegacyMoney> = report.to_link().collect();
    if rows.is_empty() {
        return Ok(LegacyLinking::NothingToLink);
    }
    if report.code() != approved_code {
        return Ok(LegacyLinking::ListChanged);
    }
    let ids: Vec<Uuid> = rows.iter().map(|_| Uuid::now_v7()).collect();
    let companies: Vec<Uuid> = rows.iter().map(|row| row.company_id).collect();
    let allocations: Vec<Option<Uuid>> = rows.iter().map(|row| row.allocation_id).collect();
    let sales: Vec<Option<Uuid>> = rows.iter().map(|row| row.sale_id).collect();
    let titles: Vec<Option<Uuid>> = rows.iter().map(|row| row.id_of("title")).collect();
    let commissions: Vec<Option<Uuid>> = rows.iter().map(|row| row.id_of("commission")).collect();
    sqlx::query(
        "INSERT INTO finance.sale_allocation_legacy_links
           (id, company_id, allocation_id, sale_id, title_id, commission_id, created_at)
         SELECT l.id, l.company_id, l.allocation_id, l.sale_id, l.title_id, l.commission_id, now()
         FROM unnest($1::uuid[], $2::uuid[], $3::uuid[], $4::uuid[], $5::uuid[], $6::uuid[])
           AS l (id, company_id, allocation_id, sale_id, title_id, commission_id)",
    )
    .bind(&ids)
    .bind(&companies)
    .bind(&allocations)
    .bind(&sales)
    .bind(&titles)
    .bind(&commissions)
    .execute(conn)
    .await?;
    Ok(LegacyLinking::Linked(rows.len()))
}
