use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::service_contract_repository::{
    CONTRACT_VERSION, LINKS_CHANGED, NUMBER_SEQUENCE, ServiceChanges, ServiceContractFilter,
    ServiceContractRepository, ServiceContractUsage, ServiceStatementFilter, ShortfallChargeFilter,
    WaiverAmounts,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::service_contract::{
    ServiceContract, ServiceContractRecord, ServiceLine, WAIVER_WINDOW_DAYS,
};
use crate::enterprise::entities::service_statement::{
    ServiceStatement, ServiceStatementItem, ServiceStatementRecord,
};
use crate::enterprise::entities::service_ticket_link::{
    ServiceTicketLink, ServiceTicketLinkRecord,
};
use crate::enterprise::entities::waiver_shortfall_charge::{
    ShortfallReduction, WaiverShortfallCharge,
};
use crate::enterprise::entities::withdrawal::WaiverBalance;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::service_pricing::ServicePricing;

const CHECK_VIOLATION: &str = "23514";

const CONTRACT_COLUMNS: &str = "c.id, c.company_id, c.number, c.partner_id, c.product_id,
     c.harvest_id, c.estimated_quantity, c.billing_basis, c.payment_modality, c.payment_term_days,
     c.payment_due_on, c.delivery_from, c.delivery_until, c.notes,
     c.closed_at, c.version, c.created_at, c.deleted_at";

const STATEMENT_COLUMNS: &str = "s.id, s.company_id, s.service_contract_id, s.issued_on,
     s.category_id, s.total, s.status, s.reversed_at, s.created_at";

macro_rules! waiver_measured {
    () => {
        "COALESCE((SELECT SUM(l.measured_grams)
       FROM finance.service_ticket_links l
       WHERE l.company_id = c.company_id AND l.service_contract_id = c.id), 0)"
    };
}

macro_rules! waiver_waived {
    () => {
        "COALESCE((SELECT SUM(a.quantity)
       FROM finance.withdrawal_waiver_allocations a
       JOIN finance.withdrawals w ON w.id = a.withdrawal_id AND w.company_id = a.company_id
       WHERE a.company_id = c.company_id AND a.service_contract_id = c.id
         AND a.ended_at IS NULL AND w.status IN ('pending', 'priced')), 0)"
    };
}

pub const WAIVER_REMAINING: &str = concat!(
    "(",
    waiver_measured!(),
    " - ",
    waiver_waived!(),
    ")::bigint"
);

pub const WAIVER_AMOUNTS: &str = concat!(
    waiver_measured!(),
    "::bigint, ",
    waiver_waived!(),
    "::bigint"
);

const LINK_COLUMNS: &str =
    "l.id, l.company_id, l.service_contract_id, l.ticket_id, l.statement_id, l.measured_grams,
     l.entry_movement_id, l.created_at";

fn service_error(error: sqlx::Error) -> RepositoryError {
    match error.as_database_error() {
        Some(database) if database.code().as_deref() == Some(CHECK_VIOLATION) => {
            RepositoryError::Conflict(database.constraint().unwrap_or("check").to_string())
        }
        _ => super::write_error(error),
    }
}

fn conflict(name: &str) -> RepositoryError {
    RepositoryError::Conflict(name.to_string())
}

#[derive(FromRow)]
struct ContractRow {
    id: Uuid,
    company_id: Uuid,
    number: String,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    estimated_quantity: Option<i64>,
    billing_basis: String,
    payment_modality: String,
    payment_term_days: Option<i32>,
    payment_due_on: Option<NaiveDate>,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    notes: Option<String>,
    closed_at: Option<DateTime<Utc>>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct LineRow {
    service_contract_id: Uuid,
    service_type: String,
    pricing: String,
    price: i64,
    base_moisture: Option<Decimal>,
}

#[derive(FromRow)]
struct StatementRow {
    id: Uuid,
    company_id: Uuid,
    service_contract_id: Uuid,
    issued_on: NaiveDate,
    category_id: Uuid,
    total: i64,
    status: String,
    reversed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ItemRow {
    statement_id: Uuid,
    ticket_id: Uuid,
    service_type: String,
    pricing: String,
    price: i64,
    base_moisture: Option<Decimal>,
    basis_weight_grams: i64,
    measured_moisture: Option<Decimal>,
    moisture_points: Option<Decimal>,
    value: i64,
    scale_code: String,
    second_weighing_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct LinkRow {
    id: Uuid,
    company_id: Uuid,
    service_contract_id: Uuid,
    ticket_id: Uuid,
    statement_id: Option<Uuid>,
    measured_grams: i64,
    entry_movement_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl LinkRow {
    fn into_link(self) -> ServiceTicketLink {
        ServiceTicketLink::restore(ServiceTicketLinkRecord {
            id: self.id,
            company_id: self.company_id,
            service_contract_id: self.service_contract_id,
            ticket_id: self.ticket_id,
            statement_id: self.statement_id,
            measured_grams: self.measured_grams,
            entry_movement_id: self.entry_movement_id,
            created_at: self.created_at,
        })
    }
}

fn pricing_of(
    pricing: &str,
    price: i64,
    base_moisture: Option<Decimal>,
) -> Result<ServicePricing, RepositoryError> {
    ServicePricing::new(pricing.parse().map_err(corrupt)?, price, base_moisture).map_err(corrupt)
}

async fn assemble(
    conn: &mut PgConnection,
    rows: Vec<ContractRow>,
) -> Result<Vec<ServiceContract>, RepositoryError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let lines: Vec<LineRow> = sqlx::query_as(
        "SELECT service_contract_id, service_type, pricing, price, base_moisture
         FROM finance.service_lines WHERE service_contract_id = ANY($1)
         ORDER BY service_contract_id, service_type",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut of_contract: HashMap<Uuid, Vec<ServiceLine>> = HashMap::new();
    for line in lines {
        let pricing = pricing_of(&line.pricing, line.price, line.base_moisture)?;
        of_contract
            .entry(line.service_contract_id)
            .or_default()
            .push(ServiceLine::new(
                line.service_type.parse().map_err(corrupt)?,
                pricing,
            ));
    }
    rows.into_iter()
        .map(|row| {
            ServiceContract::restore(ServiceContractRecord {
                lines: of_contract.remove(&row.id).unwrap_or_default(),
                id: row.id,
                company_id: row.company_id,
                number: row.number,
                partner_id: row.partner_id,
                product_id: row.product_id,
                harvest_id: row.harvest_id,
                estimated_quantity: row.estimated_quantity,
                billing_basis: row.billing_basis.parse().map_err(corrupt)?,
                payment_modality: row.payment_modality.parse().map_err(corrupt)?,
                payment_term_days: row.payment_term_days,
                payment_due_on: row.payment_due_on,
                delivery_from: row.delivery_from,
                delivery_until: row.delivery_until,
                notes: row.notes,
                closed_at: row.closed_at,
                version: row.version,
                created_at: row.created_at,
                deleted_at: row.deleted_at,
            })
            .map_err(corrupt)
        })
        .collect()
}

async fn assemble_statements(
    conn: &mut PgConnection,
    rows: Vec<StatementRow>,
) -> Result<Vec<ServiceStatement>, RepositoryError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let items: Vec<ItemRow> = sqlx::query_as(
        "SELECT statement_id, ticket_id, service_type, pricing, price, base_moisture,
                basis_weight_grams, measured_moisture, moisture_points, value, scale_code,
                second_weighing_at
         FROM finance.service_statement_items WHERE statement_id = ANY($1)
         ORDER BY statement_id, second_weighing_at, ticket_id, service_type",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut of_statement: HashMap<Uuid, Vec<ServiceStatementItem>> = HashMap::new();
    for item in items {
        let pricing = pricing_of(&item.pricing, item.price, item.base_moisture)?;
        of_statement
            .entry(item.statement_id)
            .or_default()
            .push(ServiceStatementItem {
                ticket_id: item.ticket_id,
                scale_code: item.scale_code,
                second_weighing_at: item.second_weighing_at,
                service_type: item.service_type.parse().map_err(corrupt)?,
                pricing,
                basis_weight_grams: item.basis_weight_grams,
                measured_moisture: item.measured_moisture,
                moisture_points: item.moisture_points,
                value: item.value,
            });
    }
    rows.into_iter()
        .map(|row| {
            Ok(ServiceStatement::restore(ServiceStatementRecord {
                items: of_statement.remove(&row.id).unwrap_or_default(),
                id: row.id,
                company_id: row.company_id,
                service_contract_id: row.service_contract_id,
                issued_on: row.issued_on,
                category_id: row.category_id,
                total: row.total,
                status: row.status.parse().map_err(corrupt)?,
                reversed_at: row.reversed_at,
                created_at: row.created_at,
            }))
        })
        .collect()
}

pub async fn highest_sequence(
    conn: &mut PgConnection,
    company_id: Uuid,
    year: i32,
) -> Result<Option<i64>, RepositoryError> {
    let numbers: Vec<String> = sqlx::query_scalar(
        "SELECT number FROM finance.service_contracts WHERE company_id = $1 AND number LIKE $2",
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
    contract: &ServiceContract,
) -> Result<(), RepositoryError> {
    let year = contract.registered_year();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "finance.contract_number:{}:service_contract:{year}",
            contract.company_id()
        ))
        .execute(&mut *conn)
        .await?;
    let highest = highest_sequence(conn, contract.company_id(), year).await?;
    if *contract.number() != ContractNumber::following(highest, year) {
        return Err(conflict(NUMBER_SEQUENCE));
    }
    Ok(())
}

async fn write_lines(
    conn: &mut PgConnection,
    contract: &ServiceContract,
) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM finance.service_lines WHERE service_contract_id = $1")
        .bind(contract.id())
        .execute(&mut *conn)
        .await?;
    for line in contract.lines() {
        let pricing = line.pricing();
        sqlx::query(
            "INSERT INTO finance.service_lines
               (service_contract_id, company_id, service_type, pricing, price, base_moisture)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(contract.id())
        .bind(contract.company_id())
        .bind(line.service_type().as_str())
        .bind(pricing.kind().as_str())
        .bind(pricing.price())
        .bind(pricing.base_moisture())
        .execute(&mut *conn)
        .await
        .map_err(service_error)?;
    }
    Ok(())
}

async fn insert_contract(
    conn: &mut PgConnection,
    contract: &ServiceContract,
) -> Result<(), RepositoryError> {
    let payment = contract.payment();
    sqlx::query(
        "INSERT INTO finance.service_contracts
           (id, company_id, number, partner_id, product_id, harvest_id, estimated_quantity,
            billing_basis, payment_modality, payment_term_days, payment_due_on, delivery_from,
            delivery_until, notes, closed_at, version, created_at, deleted_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(contract.id())
    .bind(contract.company_id())
    .bind(contract.number().as_str())
    .bind(contract.partner_id())
    .bind(contract.product_id())
    .bind(contract.harvest_id())
    .bind(contract.estimated_quantity())
    .bind(contract.billing_basis().as_str())
    .bind(payment.modality().as_str())
    .bind(payment.term_days())
    .bind(payment.due_on())
    .bind(contract.delivery_from())
    .bind(contract.delivery_until())
    .bind(contract.notes())
    .bind(contract.closed_at())
    .bind(contract.version())
    .bind(contract.created_at())
    .bind(contract.deleted_at())
    .execute(&mut *conn)
    .await
    .map_err(service_error)?;
    write_lines(conn, contract).await
}

async fn update_contract(
    conn: &mut PgConnection,
    contract: &ServiceContract,
) -> Result<(), RepositoryError> {
    let payment = contract.payment();
    let updated = sqlx::query(
        "UPDATE finance.service_contracts
         SET number = $4, partner_id = $5, product_id = $6, harvest_id = $7,
             estimated_quantity = $8, billing_basis = $9, payment_modality = $10,
             payment_term_days = $11, payment_due_on = $12, delivery_from = $13,
             delivery_until = $14, notes = $15, closed_at = $16, deleted_at = $17,
             version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $3 AND deleted_at IS NULL",
    )
    .bind(contract.id())
    .bind(contract.company_id())
    .bind(contract.version())
    .bind(contract.number().as_str())
    .bind(contract.partner_id())
    .bind(contract.product_id())
    .bind(contract.harvest_id())
    .bind(contract.estimated_quantity())
    .bind(contract.billing_basis().as_str())
    .bind(payment.modality().as_str())
    .bind(payment.term_days())
    .bind(payment.due_on())
    .bind(contract.delivery_from())
    .bind(contract.delivery_until())
    .bind(contract.notes())
    .bind(contract.closed_at())
    .bind(contract.deleted_at())
    .execute(&mut *conn)
    .await
    .map_err(service_error)?;
    if updated.rows_affected() != 1 {
        return Err(conflict(CONTRACT_VERSION));
    }
    if contract.is_removed() {
        let in_use: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.service_ticket_links
                            WHERE company_id = $1 AND service_contract_id = $2)
                 OR EXISTS (SELECT 1 FROM finance.service_statements
                            WHERE company_id = $1 AND service_contract_id = $2)",
        )
        .bind(contract.company_id())
        .bind(contract.id())
        .fetch_one(&mut *conn)
        .await?;
        if in_use {
            return Err(conflict("finance.service_contracts_in_use"));
        }
        return Ok(());
    }
    write_lines(conn, contract).await
}

/// Inserts the suggested categories when the company has no service contract row yet (removed
/// ones included); answers the records of the rows actually inserted.
async fn seed_categories(
    conn: &mut PgConnection,
    changes: &ServiceChanges,
) -> Result<Vec<ActionPerformed>, RepositoryError> {
    let Some(first) = changes.seeded_categories.first() else {
        return Ok(Vec::new());
    };
    let company_id = first.category.company_id();
    let has_rows: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM finance.service_contracts WHERE company_id = $1)",
    )
    .bind(company_id)
    .fetch_one(&mut *conn)
    .await?;
    if has_rows {
        return Ok(Vec::new());
    }
    let mut inserted = Vec::new();
    for seeded in &changes.seeded_categories {
        let category = &seeded.category;
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO finance.categories
               (id, company_id, name, kind, system_key, created_at, deleted_at, is_payroll)
             VALUES ($1, $2, $3, $4, NULL, $5, NULL, false)
             ON CONFLICT (company_id, name) WHERE deleted_at IS NULL DO NOTHING
             RETURNING id",
        )
        .bind(category.id())
        .bind(category.company_id())
        .bind(category.name())
        .bind(category.kind().as_str())
        .bind(category.created_at())
        .fetch_optional(&mut *conn)
        .await?;
        if id.is_some() {
            inserted.push(seeded.action.clone());
        }
    }
    Ok(inserted)
}

async fn insert_statement(
    conn: &mut PgConnection,
    statement: &ServiceStatement,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.service_statements
           (id, company_id, service_contract_id, issued_on, category_id, total, status,
            reversed_at, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(statement.id())
    .bind(statement.company_id())
    .bind(statement.service_contract_id())
    .bind(statement.issued_on())
    .bind(statement.category_id())
    .bind(statement.total())
    .bind(statement.status().as_str())
    .bind(statement.reversed_at())
    .bind(statement.created_at())
    .execute(&mut *conn)
    .await
    .map_err(service_error)?;
    for item in statement.items() {
        sqlx::query(
            "INSERT INTO finance.service_statement_items
               (statement_id, company_id, ticket_id, service_type, pricing, price, base_moisture,
                basis_weight_grams, measured_moisture, moisture_points, value, scale_code,
                second_weighing_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(statement.id())
        .bind(statement.company_id())
        .bind(item.ticket_id)
        .bind(item.service_type.as_str())
        .bind(item.pricing.kind().as_str())
        .bind(item.pricing.price())
        .bind(item.pricing.base_moisture())
        .bind(item.basis_weight_grams)
        .bind(item.measured_moisture)
        .bind(item.moisture_points)
        .bind(item.value)
        .bind(&item.scale_code)
        .bind(item.second_weighing_at)
        .execute(&mut *conn)
        .await
        .map_err(service_error)?;
    }
    let tickets = statement.ticket_ids();
    let billed = sqlx::query(
        "UPDATE finance.service_ticket_links SET statement_id = $1
         WHERE company_id = $2 AND service_contract_id = $3 AND ticket_id = ANY($4)
           AND statement_id IS NULL",
    )
    .bind(statement.id())
    .bind(statement.company_id())
    .bind(statement.service_contract_id())
    .bind(&tickets)
    .execute(&mut *conn)
    .await?;
    if usize::try_from(billed.rows_affected()).unwrap_or(usize::MAX) != tickets.len() {
        return Err(conflict(LINKS_CHANGED));
    }
    Ok(())
}

async fn reverse_statement(
    conn: &mut PgConnection,
    statement: &ServiceStatement,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE finance.service_statements SET status = $3, reversed_at = $4
         WHERE id = $1 AND company_id = $2 AND status = 'confirmed'",
    )
    .bind(statement.id())
    .bind(statement.company_id())
    .bind(statement.status().as_str())
    .bind(statement.reversed_at())
    .execute(&mut *conn)
    .await
    .map_err(service_error)?;
    if updated.rows_affected() != 1 {
        return Err(conflict("finance.service_statements"));
    }
    sqlx::query(
        "UPDATE finance.service_ticket_links SET statement_id = NULL
         WHERE company_id = $1 AND statement_id = $2",
    )
    .bind(statement.company_id())
    .bind(statement.id())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn mark_removed(
    conn: &mut PgConnection,
    attachment: &crate::enterprise::entities::contract_attachment::ContractAttachment,
) -> Result<bool, RepositoryError> {
    super::service_contract_attachment_repository::mark_removed(conn, attachment).await
}

/// Writes the service contracts' changes of one commit, in the lock order of ADR 0034 D5: the
/// contract (its row, or its version compare-and-swap), then its links, then its statements.
/// Answers the records of the suggested categories actually inserted.
pub async fn write_service(
    conn: &mut PgConnection,
    changes: &ServiceChanges,
) -> Result<Vec<ActionPerformed>, RepositoryError> {
    if changes.is_empty() {
        return Ok(Vec::new());
    }
    let mut seeded = Vec::new();
    for change in &changes.contracts {
        match change {
            Stored::New(contract) => {
                if changes.suggested_numbers.contains(&contract.id()) {
                    claim_suggested_number(conn, contract).await?;
                }
                seeded.extend(seed_categories(conn, changes).await?);
                insert_contract(conn, contract).await?;
            }
            Stored::Changed(contract) => update_contract(conn, contract).await?,
        }
    }
    for touch in &changes.touched {
        let updated = sqlx::query(
            "UPDATE finance.service_contracts SET version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $3 AND deleted_at IS NULL
               AND (NOT $4 OR closed_at IS NULL)",
        )
        .bind(touch.id)
        .bind(touch.company_id)
        .bind(touch.version)
        .bind(touch.open_only)
        .execute(&mut *conn)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict(CONTRACT_VERSION));
        }
    }
    for link in &changes.links {
        sqlx::query(
            "INSERT INTO finance.service_ticket_links
               (id, company_id, service_contract_id, ticket_id, statement_id, created_at,
                measured_grams, entry_movement_id)
             VALUES ($1, $2, $3, $4, NULL, $5, $6, $7)",
        )
        .bind(link.id())
        .bind(link.company_id())
        .bind(link.service_contract_id())
        .bind(link.ticket_id())
        .bind(link.created_at())
        .bind(link.measured_grams())
        .bind(link.entry_movement_id())
        .execute(&mut *conn)
        .await
        .map_err(service_error)?;
    }
    for link in &changes.unlinked {
        let deleted = sqlx::query(
            "DELETE FROM finance.service_ticket_links
             WHERE id = $1 AND company_id = $2 AND service_contract_id = $3
               AND statement_id IS NULL",
        )
        .bind(link.id())
        .bind(link.company_id())
        .bind(link.service_contract_id())
        .execute(&mut *conn)
        .await?;
        if deleted.rows_affected() != 1 {
            return Err(conflict(LINKS_CHANGED));
        }
    }
    for link in &changes.measured {
        let updated = sqlx::query(
            "UPDATE finance.service_ticket_links SET measured_grams = $4, entry_movement_id = $5
             WHERE id = $1 AND company_id = $2 AND service_contract_id = $3",
        )
        .bind(link.id())
        .bind(link.company_id())
        .bind(link.service_contract_id())
        .bind(link.measured_grams())
        .bind(link.entry_movement_id())
        .execute(&mut *conn)
        .await
        .map_err(service_error)?;
        if updated.rows_affected() != 1 {
            return Err(conflict(LINKS_CHANGED));
        }
    }
    for change in &changes.statements {
        match change {
            Stored::New(statement) => insert_statement(conn, statement).await?,
            Stored::Changed(statement) => reverse_statement(conn, statement).await?,
        }
    }
    for attachment in &changes.removed_attachments {
        if !mark_removed(conn, attachment).await? {
            return Err(conflict("finance.service_contract_attachments"));
        }
    }
    for change in &changes.contracts {
        let contract = change.entity();
        if contract.is_removed()
            && super::service_contract_attachment_repository::kept_of(
                conn,
                contract.company_id(),
                contract.id(),
            )
            .await?
                > 0
        {
            return Err(conflict("finance.service_contract_attachments"));
        }
    }
    Ok(seeded)
}

pub struct PgServiceContractRepository {
    pool: PgPool,
}

impl PgServiceContractRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn contracts(
        &self,
        sql: String,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ServiceContract>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<ContractRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(company_id)
            .bind(ids)
            .fetch_all(&mut *conn)
            .await?;
        assemble(&mut conn, rows).await
    }
}

#[async_trait]
impl ServiceContractRepository for PgServiceContractRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ServiceContract>, RepositoryError> {
        Ok(self
            .contracts(
                format!(
                    "SELECT {CONTRACT_COLUMNS} FROM finance.service_contracts c
                     WHERE c.company_id = $1 AND c.id = ANY($2) AND c.deleted_at IS NULL"
                ),
                company_id,
                &[id],
            )
            .await?
            .pop())
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ServiceContract>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.contracts(
            format!(
                "SELECT {CONTRACT_COLUMNS} FROM finance.service_contracts c
                 WHERE c.company_id = $1 AND c.id = ANY($2)"
            ),
            company_id,
            ids,
        )
        .await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ServiceContractFilter,
        page: &PageRequest,
    ) -> Result<Page<ServiceContract>, RepositoryError> {
        let number = filter
            .number
            .as_deref()
            .map(str::trim)
            .filter(|number| !number.is_empty())
            .map(str::to_lowercase);
        let conditions = "c.company_id = $1 AND c.deleted_at IS NULL
            AND ($2::uuid IS NULL OR c.partner_id = $2)
            AND ($3::uuid IS NULL OR c.product_id = $3)
            AND ($4::uuid IS NULL OR c.harvest_id = $4)
            AND ($5::boolean IS NULL OR (c.closed_at IS NULL) = $5)
            AND ($6::text IS NULL OR lower(c.number) = $6)
            AND ($7::boolean IS NULL OR EXISTS (
                  SELECT 1 FROM finance.service_contract_attachments a
                  WHERE a.company_id = c.company_id AND a.service_contract_id = c.id
                    AND a.removed_at IS NULL) = $7)";
        let mut conn = self.pool.acquire().await?;
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.service_contracts c WHERE {conditions}"
        )))
        .bind(company_id)
        .bind(filter.partner_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(filter.open)
        .bind(&number)
        .bind(filter.signed)
        .fetch_one(&mut *conn)
        .await?;
        let rows: Vec<ContractRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {CONTRACT_COLUMNS} FROM finance.service_contracts c WHERE {conditions}
             ORDER BY c.created_at DESC, c.id DESC LIMIT $8 OFFSET $9"
        )))
        .bind(company_id)
        .bind(filter.partner_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(filter.open)
        .bind(&number)
        .bind(filter.signed)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        Ok(Page {
            items: assemble(&mut conn, rows).await?,
            total,
        })
    }

    async fn number_taken(
        &self,
        company_id: Uuid,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.service_contracts
             WHERE company_id = $1 AND lower(number) = lower($2) AND deleted_at IS NULL
               AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(number.as_str())
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        highest_sequence(&mut conn, company_id, year).await
    }

    async fn waiver_balances(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
        on: NaiveDate,
    ) -> Result<Vec<WaiverBalance>, RepositoryError> {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT c.id, {WAIVER_REMAINING} AS remaining
             FROM finance.service_contracts c
             WHERE c.company_id = $1 AND c.partner_id = $2 AND c.product_id = $3
               AND c.deleted_at IS NULL
               AND c.delivery_from <= $4 AND $4 <= c.delivery_until + $5::integer
             ORDER BY c.created_at, c.id"
        )))
        .bind(company_id)
        .bind(partner_id)
        .bind(product_id)
        .bind(on)
        .bind(WAIVER_WINDOW_DAYS as i32)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(service_contract_id, remaining)| WaiverBalance {
                service_contract_id,
                remaining,
            })
            .collect())
    }

    async fn waiver_amounts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, WaiverAmounts>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        super::shortfall_charges::amounts(&mut conn, company_id, contract_ids).await
    }

    async fn shortfall_charge(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WaiverShortfallCharge>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        Ok(
            super::shortfall_charges::load(&mut conn, company_id, None, &[id])
                .await?
                .pop(),
        )
    }

    async fn shortfall_charges(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<WaiverShortfallCharge>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        super::shortfall_charges::load(&mut conn, company_id, Some(contract_ids), &[]).await
    }

    async fn list_shortfall_charges(
        &self,
        company_id: Uuid,
        filter: &ShortfallChargeFilter,
        page: &PageRequest,
    ) -> Result<Page<WaiverShortfallCharge>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        super::shortfall_charges::list(&mut conn, company_id, filter, page).await
    }

    async fn shortfall_reductions(
        &self,
        company_id: Uuid,
        charge_ids: &[Uuid],
    ) -> Result<Vec<ShortfallReduction>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        super::shortfall_charges::reductions(&mut conn, company_id, charge_ids).await
    }

    async fn usage(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<ServiceContractUsage, RepositoryError> {
        let (links, statements, confirmed_statements): (i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM finance.service_ticket_links
                WHERE company_id = $1 AND service_contract_id = $2),
               (SELECT count(*) FROM finance.service_statements
                WHERE company_id = $1 AND service_contract_id = $2),
               (SELECT count(*) FROM finance.service_statements
                WHERE company_id = $1 AND service_contract_id = $2 AND status = 'confirmed')",
        )
        .bind(company_id)
        .bind(contract_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(ServiceContractUsage {
            links,
            statements,
            confirmed_statements,
        })
    }

    async fn links_of_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<ServiceTicketLink>, RepositoryError> {
        if ticket_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<LinkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {LINK_COLUMNS} FROM finance.service_ticket_links l
             WHERE l.company_id = $1 AND l.ticket_id = ANY($2)"
        )))
        .bind(company_id)
        .bind(ticket_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(LinkRow::into_link).collect())
    }

    async fn links(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        billed: Option<bool>,
        page: &PageRequest,
    ) -> Result<Page<ServiceTicketLink>, RepositoryError> {
        let conditions = "l.company_id = $1 AND l.service_contract_id = $2
            AND ($3::boolean IS NULL OR (l.statement_id IS NOT NULL) = $3)";
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.service_ticket_links l WHERE {conditions}"
        )))
        .bind(company_id)
        .bind(contract_id)
        .bind(billed)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<LinkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {LINK_COLUMNS} FROM finance.service_ticket_links l WHERE {conditions}
             ORDER BY l.created_at, l.id LIMIT $4 OFFSET $5"
        )))
        .bind(company_id)
        .bind(contract_id)
        .bind(billed)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows.into_iter().map(LinkRow::into_link).collect(),
            total,
        })
    }

    async fn first_links(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        billed: bool,
        limit: usize,
    ) -> Result<Vec<ServiceTicketLink>, RepositoryError> {
        let rows: Vec<LinkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {LINK_COLUMNS} FROM finance.service_ticket_links l
             WHERE l.company_id = $1 AND l.service_contract_id = $2
               AND (l.statement_id IS NOT NULL) = $3
             ORDER BY l.created_at, l.id LIMIT $4"
        )))
        .bind(company_id)
        .bind(contract_id)
        .bind(billed)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(LinkRow::into_link).collect())
    }

    async fn statement(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ServiceStatement>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<StatementRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {STATEMENT_COLUMNS} FROM finance.service_statements s
             WHERE s.company_id = $1 AND s.id = $2"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        Ok(assemble_statements(&mut conn, rows).await?.pop())
    }

    async fn statements(
        &self,
        company_id: Uuid,
        filter: &ServiceStatementFilter,
        page: &PageRequest,
    ) -> Result<Page<ServiceStatement>, RepositoryError> {
        let conditions = "s.company_id = $1
            AND ($2::uuid IS NULL OR s.service_contract_id = $2)
            AND ($3::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM finance.service_contracts c
                  WHERE c.id = s.service_contract_id AND c.company_id = s.company_id
                    AND c.partner_id = $3))
            AND ($4::text IS NULL OR s.status = $4)
            AND ($5::date IS NULL OR s.issued_on >= $5)
            AND ($6::date IS NULL OR s.issued_on <= $6)";
        let status = filter.status.map(|status| status.as_str());
        let mut conn = self.pool.acquire().await?;
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.service_statements s WHERE {conditions}"
        )))
        .bind(company_id)
        .bind(filter.service_contract_id)
        .bind(filter.partner_id)
        .bind(status)
        .bind(filter.from)
        .bind(filter.until)
        .fetch_one(&mut *conn)
        .await?;
        let rows: Vec<StatementRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {STATEMENT_COLUMNS} FROM finance.service_statements s WHERE {conditions}
             ORDER BY s.issued_on DESC, s.id DESC LIMIT $7 OFFSET $8"
        )))
        .bind(company_id)
        .bind(filter.service_contract_id)
        .bind(filter.partner_id)
        .bind(status)
        .bind(filter.from)
        .bind(filter.until)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        Ok(Page {
            items: assemble_statements(&mut conn, rows).await?,
            total,
        })
    }

    async fn confirmed_statements(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ServiceStatement>, RepositoryError> {
        if contract_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<StatementRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {STATEMENT_COLUMNS} FROM finance.service_statements s
             WHERE s.company_id = $1 AND s.service_contract_id = ANY($2)
               AND s.status = 'confirmed'
             ORDER BY s.issued_on, s.id"
        )))
        .bind(company_id)
        .bind(contract_ids)
        .fetch_all(&mut *conn)
        .await?;
        assemble_statements(&mut conn, rows).await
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
            "SELECT id, number FROM finance.service_contracts
             WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn open_client_products(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
        Ok(sqlx::query_as(
            "SELECT DISTINCT partner_id, product_id FROM finance.service_contracts
             WHERE company_id = $1 AND closed_at IS NULL AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?)
    }
}
