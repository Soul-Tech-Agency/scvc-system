use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt, write_error};
use crate::application::repositories::traits::partner_contract_repository::{
    OpenToDeliverQuery, PartnerContractFilter, PartnerContractLoad, PartnerContractRepository,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::partner_contract::{
    PartnerContract, PartnerContractRecord, Stamp,
};
use crate::enterprise::value_objects::contract_number::ContractNumber;

const COLUMNS: &str = "id, company_id, number, seller_id, buyer_id, product_id, harvest_id,
     quantity, price_per_sack, delivery_from, delivery_until, notes, closed_at, closed_by,
     removed_at, removed_by, version, created_at, created_by";

#[derive(FromRow)]
struct PartnerContractRow {
    id: Uuid,
    company_id: Uuid,
    number: String,
    seller_id: Uuid,
    buyer_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    quantity: i64,
    price_per_sack: i64,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    notes: Option<String>,
    closed_at: Option<DateTime<Utc>>,
    closed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
    removed_by: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    created_by: Uuid,
}

fn stamp(at: Option<DateTime<Utc>>, by: Option<Uuid>) -> Option<Stamp> {
    Some(Stamp { at: at?, by: by? })
}

impl PartnerContractRow {
    fn into_entity(self) -> Result<PartnerContract, RepositoryError> {
        PartnerContract::restore(PartnerContractRecord {
            id: self.id,
            company_id: self.company_id,
            number: self.number,
            seller_id: self.seller_id,
            buyer_id: self.buyer_id,
            product_id: self.product_id,
            harvest_id: self.harvest_id,
            quantity: self.quantity,
            price_per_sack: self.price_per_sack,
            delivery_from: self.delivery_from,
            delivery_until: self.delivery_until,
            notes: self.notes,
            closed: stamp(self.closed_at, self.closed_by),
            removed: stamp(self.removed_at, self.removed_by),
            version: self.version,
            created: Stamp {
                at: self.created_at,
                by: self.created_by,
            },
        })
        .map_err(corrupt)
    }
}

#[derive(FromRow)]
struct LoadRow {
    id: Uuid,
    partner_contract_id: Uuid,
    withdrawn_on: NaiveDate,
    ticket_id: Option<Uuid>,
    quantity: i64,
    harvest_id: Option<Uuid>,
    status: String,
}

pub struct PgPartnerContractRepository {
    pool: PgPool,
}

impl PgPartnerContractRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub async fn highest_sequence(
    conn: &mut PgConnection,
    company_id: Uuid,
    year: i32,
) -> Result<Option<i64>, RepositoryError> {
    let numbers: Vec<String> = sqlx::query_scalar(
        "SELECT number FROM finance.partner_contracts
         WHERE company_id = $1 AND number LIKE $2",
    )
    .bind(company_id)
    .bind(format!("%/{year}"))
    .fetch_all(&mut *conn)
    .await?;
    Ok(numbers
        .iter()
        .filter_map(|number| ContractNumber::new(number).ok()?.sequence_in(year))
        .max())
}

async fn claim_suggested_number(
    conn: &mut PgConnection,
    contract: &PartnerContract,
) -> Result<(), RepositoryError> {
    let year = contract.registered_year();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "finance.contract_number:{}:partner_contract:{year}",
            contract.company_id()
        ))
        .execute(&mut *conn)
        .await?;
    let highest = highest_sequence(conn, contract.company_id(), year).await?;
    if *contract.number() != ContractNumber::following(highest, year) {
        return Err(conflict("partner_contracts_number_sequence"));
    }
    Ok(())
}

async fn require_shareholder(
    conn: &mut PgConnection,
    contract: &PartnerContract,
) -> Result<(), RepositoryError> {
    let found: Option<Uuid> = sqlx::query_scalar(
        "SELECT partner_id FROM finance.settings_shareholders
         WHERE company_id = $1 AND partner_id = $2
         FOR SHARE",
    )
    .bind(contract.company_id())
    .bind(contract.seller_id())
    .fetch_optional(&mut *conn)
    .await?;
    if found.is_none() {
        return Err(conflict("partner_contracts_seller"));
    }
    Ok(())
}

pub async fn write_partner_contract(
    conn: &mut PgConnection,
    change: &Stored<PartnerContract>,
    suggested: bool,
) -> Result<(), RepositoryError> {
    let contract = change.entity();
    let closed = contract.closed();
    let removed = contract.removed();
    match change {
        Stored::New(_) => {
            if suggested {
                claim_suggested_number(conn, contract).await?;
            }
            require_shareholder(conn, contract).await?;
            sqlx::query(
                "INSERT INTO finance.partner_contracts
                   (id, company_id, number, seller_id, buyer_id, product_id, harvest_id,
                    quantity, price_per_sack, delivery_from, delivery_until, notes, closed_at,
                    closed_by, removed_at, removed_by, version, created_at, created_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17, $18, $19)",
            )
            .bind(contract.id())
            .bind(contract.company_id())
            .bind(contract.number().as_str())
            .bind(contract.seller_id())
            .bind(contract.buyer_id())
            .bind(contract.product_id())
            .bind(contract.harvest_id())
            .bind(contract.quantity())
            .bind(contract.price_per_sack())
            .bind(contract.delivery_from())
            .bind(contract.delivery_until())
            .bind(contract.notes())
            .bind(closed.map(|stamp| stamp.at))
            .bind(closed.map(|stamp| stamp.by))
            .bind(removed.map(|stamp| stamp.at))
            .bind(removed.map(|stamp| stamp.by))
            .bind(contract.version())
            .bind(contract.created().at)
            .bind(contract.created().by)
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
        }
        Stored::Changed(_) => {
            let updated = sqlx::query(
                "UPDATE finance.partner_contracts
                 SET number = $4, buyer_id = $5, quantity = $6, price_per_sack = $7,
                     delivery_from = $8, delivery_until = $9, notes = $10, closed_at = $11,
                     closed_by = $12, removed_at = $13, removed_by = $14, version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3 AND removed_at IS NULL",
            )
            .bind(contract.id())
            .bind(contract.company_id())
            .bind(contract.version())
            .bind(contract.number().as_str())
            .bind(contract.buyer_id())
            .bind(contract.quantity())
            .bind(contract.price_per_sack())
            .bind(contract.delivery_from())
            .bind(contract.delivery_until())
            .bind(contract.notes())
            .bind(closed.map(|stamp| stamp.at))
            .bind(closed.map(|stamp| stamp.by))
            .bind(removed.map(|stamp| stamp.at))
            .bind(removed.map(|stamp| stamp.by))
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
            if updated.rows_affected() != 1 {
                return Err(conflict("partner_contracts"));
            }
            if removed.is_some() {
                let linked: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM finance.withdrawals
                       WHERE company_id = $1 AND partner_contract_id = $2)",
                )
                .bind(contract.company_id())
                .bind(contract.id())
                .fetch_one(&mut *conn)
                .await?;
                if linked {
                    return Err(conflict("partner_contracts_loads"));
                }
            }
        }
    }
    Ok(())
}

#[async_trait]
impl PartnerContractRepository for PgPartnerContractRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerContract>, RepositoryError> {
        sqlx::query_as::<_, PartnerContractRow>(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM finance.partner_contracts
             WHERE company_id = $1 AND id = $2 AND removed_at IS NULL"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(PartnerContractRow::into_entity)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerContractFilter,
        page: &PageRequest,
    ) -> Result<Page<PartnerContract>, RepositoryError> {
        const WHERE: &str = "company_id = $1 AND removed_at IS NULL
             AND ($2::boolean IS NULL OR (closed_at IS NULL) = $2)
             AND ($3::uuid IS NULL OR seller_id = $3)
             AND ($4::uuid IS NULL OR buyer_id = $4)
             AND ($5::uuid IS NULL OR product_id = $5)
             AND ($6::uuid IS NULL OR harvest_id = $6)
             AND ($7::text IS NULL OR lower(number) = lower(btrim($7)))";
        let number = filter.number.as_deref().map(str::trim);
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.partner_contracts WHERE {WHERE}"
        )))
        .bind(company_id)
        .bind(filter.open)
        .bind(filter.seller_id)
        .bind(filter.buyer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(number)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<PartnerContractRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM finance.partner_contracts WHERE {WHERE}
             ORDER BY created_at DESC, id DESC
             LIMIT $8 OFFSET $9"
        )))
        .bind(company_id)
        .bind(filter.open)
        .bind(filter.seller_id)
        .bind(filter.buyer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(number)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(PartnerContractRow::into_entity)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn find_all(
        &self,
        company_id: Uuid,
        filter: &PartnerContractFilter,
    ) -> Result<Vec<PartnerContract>, RepositoryError> {
        let rows: Vec<PartnerContractRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM finance.partner_contracts
             WHERE company_id = $1 AND removed_at IS NULL
               AND ($2::boolean IS NULL OR (closed_at IS NULL) = $2)
               AND ($3::uuid IS NULL OR seller_id = $3)
               AND ($4::uuid IS NULL OR buyer_id = $4)
               AND ($5::uuid IS NULL OR product_id = $5)
               AND ($6::uuid IS NULL OR harvest_id = $6)
             ORDER BY created_at DESC, id DESC"
        )))
        .bind(company_id)
        .bind(filter.open)
        .bind(filter.seller_id)
        .bind(filter.buyer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(PartnerContractRow::into_entity)
            .collect()
    }

    async fn open_pairs(
        &self,
        company_id: Uuid,
        pairs: &[(Uuid, Uuid)],
    ) -> Result<HashSet<(Uuid, Uuid)>, RepositoryError> {
        if pairs.is_empty() {
            return Ok(HashSet::new());
        }
        let (sellers, products): (Vec<Uuid>, Vec<Uuid>) = pairs.iter().copied().unzip();
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT c.seller_id, c.product_id
             FROM finance.partner_contracts c
             JOIN unnest($2::uuid[], $3::uuid[]) AS wanted(seller_id, product_id)
               ON wanted.seller_id = c.seller_id AND wanted.product_id = c.product_id
             WHERE c.company_id = $1 AND c.removed_at IS NULL AND c.closed_at IS NULL",
        )
        .bind(company_id)
        .bind(sellers)
        .bind(products)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn delivered(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT partner_contract_id,
                    LEAST(sum(quantity), 9223372036854775807)::bigint
             FROM finance.withdrawals
             WHERE company_id = $1 AND partner_contract_id = ANY($2)
             GROUP BY partner_contract_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn numbers(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, number FROM finance.partner_contracts
             WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn loads(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<PartnerContractLoad>, RepositoryError> {
        let rows: Vec<LoadRow> = sqlx::query_as(
            "SELECT id, partner_contract_id, withdrawn_on, ticket_id, quantity, harvest_id, status
             FROM finance.withdrawals
             WHERE company_id = $1 AND partner_contract_id = $2
             ORDER BY withdrawn_on, id",
        )
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(PartnerContractLoad {
                    withdrawal_id: row.id,
                    partner_contract_id: row.partner_contract_id,
                    withdrawn_on: row.withdrawn_on,
                    ticket_id: row.ticket_id,
                    quantity: row.quantity,
                    harvest_id: row.harvest_id,
                    fee_status: row.status.parse().map_err(corrupt)?,
                })
            })
            .collect()
    }

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        highest_sequence(&mut conn, company_id, year).await
    }

    async fn number_taken(
        &self,
        company_id: Uuid,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.partner_contracts
               WHERE company_id = $1 AND lower(number) = lower($2) AND removed_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(number.as_str())
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn seller_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT seller_id FROM finance.partner_contracts
             WHERE company_id = $1 AND removed_at IS NULL
             ORDER BY seller_id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn open_to_deliver(
        &self,
        company_id: Uuid,
        query: OpenToDeliverQuery,
    ) -> Result<i64, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT LEAST(COALESCE(sum(GREATEST(c.quantity - COALESCE(d.delivered, 0), 0)), 0),
                          9223372036854775807)::bigint
             FROM finance.partner_contracts c
             LEFT JOIN (
               SELECT partner_contract_id, sum(quantity) AS delivered
               FROM finance.withdrawals
               WHERE company_id = $1 AND partner_contract_id IS NOT NULL
               GROUP BY partner_contract_id
             ) d ON d.partner_contract_id = c.id
             WHERE c.company_id = $1 AND c.seller_id = $2 AND c.product_id = $3
               AND c.harvest_id = $4 AND c.closed_at IS NULL AND c.removed_at IS NULL
               AND ($5::uuid IS NULL OR c.id <> $5)",
        )
        .bind(company_id)
        .bind(query.seller_id)
        .bind(query.product_id)
        .bind(query.harvest_id)
        .bind(query.exclude_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(total)
    }
}
