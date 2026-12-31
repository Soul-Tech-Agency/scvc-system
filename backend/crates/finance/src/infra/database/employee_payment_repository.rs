use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::PgPool;
use sqlx::types::Json;
use uuid::Uuid;

use super::corrupt;
use super::salary_lines::{self, RepeatingPeriodRow, SalaryLineRow};
use crate::application::repositories::traits::employee_payment_repository::{
    EmployeePaymentFilter, EmployeePaymentPage, EmployeePaymentRepository, SalaryHistory,
};
use crate::enterprise::entities::employee_payment::{
    Deduction, EmployeePayment, EmployeePaymentRecord,
};
use crate::enterprise::entities::repeating_salary_lines::RepeatingSalaryLines;

macro_rules! select_employee_payments {
    () => {
        "SELECT p.id, p.company_id, p.employee_id, p.kind, p.reference_month, p.amount,
                p.half_days, p.due_on, p.category_id, p.notes, p.origin, p.origin_id, p.status, p.version, p.created_at,
                p.gross_amount, p.deducted_from, p.deducted_amount, p.salary_lines,
                EXISTS (SELECT 1 FROM finance.salary_advance_parts s
                        WHERE s.company_id = p.company_id AND s.advance_id = p.id) AS goes_on,
                COALESCE((SELECT jsonb_agg(jsonb_build_object(
                                             'salary_id', s.salary_id, 'amount', s.amount)
                                           ORDER BY s.salary_id)
                          FROM finance.salary_advance_parts s
                          WHERE s.company_id = p.company_id AND s.advance_id = p.id
                            AND s.salary_id <> s.advance_id), '[]'::jsonb) AS parts
         FROM finance.employee_payments p"
    };
}

macro_rules! filter_employee_payments {
    () => {
        " WHERE p.company_id = $1
            AND ($2::uuid IS NULL OR p.employee_id = $2)
            AND ($3::text IS NULL OR p.kind = $3)
            AND ($4::text IS NULL OR p.status = $4)
            AND ($5::date IS NULL OR p.reference_month >= $5)
            AND ($6::date IS NULL OR p.reference_month <= $6)
            AND ($7::text IS NULL OR p.origin = $7)"
    };
}

#[derive(sqlx::FromRow)]
struct EmployeePaymentRow {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    kind: String,
    reference_month: NaiveDate,
    amount: i64,
    half_days: Option<i16>,
    due_on: NaiveDate,
    category_id: Uuid,
    notes: Option<String>,
    origin: String,
    origin_id: Option<Uuid>,
    status: String,
    version: i64,
    created_at: DateTime<Utc>,
    gross_amount: Option<i64>,
    deducted_from: Option<Uuid>,
    deducted_amount: Option<i64>,
    salary_lines: Json<Vec<SalaryLineRow>>,
    goes_on: bool,
    parts: Json<Vec<PartRow>>,
}

#[derive(serde::Deserialize)]
struct PartRow {
    salary_id: Uuid,
    amount: i64,
}

fn restore(row: EmployeePaymentRow) -> Result<EmployeePayment, RepositoryError> {
    EmployeePayment::restore(EmployeePaymentRecord {
        id: row.id,
        company_id: row.company_id,
        employee_id: row.employee_id,
        kind: row.kind.parse().map_err(corrupt)?,
        reference_month: row.reference_month,
        amount: row.amount,
        half_days: row.half_days,
        due_on: row.due_on,
        category_id: row.category_id,
        notes: row.notes,
        origin: row.origin,
        origin_id: row.origin_id,
        status: row.status.parse().map_err(corrupt)?,
        version: row.version,
        created_at: row.created_at,
        gross_amount: row.gross_amount,
        deduction: row
            .deducted_from
            .zip(row.deducted_amount)
            .map(|(salary_id, amount)| Deduction { salary_id, amount }),
        lines: salary_lines::restore(row.salary_lines.0, row.gross_amount)?,
        goes_on: row.goes_on,
        parts: row
            .parts
            .0
            .into_iter()
            .map(|part| Deduction {
                salary_id: part.salary_id,
                amount: part.amount,
            })
            .collect(),
    })
    .map_err(corrupt)
}

pub struct PgEmployeePaymentRepository {
    pool: PgPool,
}

impl PgEmployeePaymentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EmployeePaymentRepository for PgEmployeePaymentRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<EmployeePayment>, RepositoryError> {
        sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            " WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(restore)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &EmployeePaymentFilter,
        page: &PageRequest,
    ) -> Result<EmployeePaymentPage, RepositoryError> {
        let kind = filter.kind.map(|kind| kind.as_str());
        let status = filter.status.map(|status| status.as_str());
        let origin = filter.origin.map(|origin| origin.as_str());
        let rows = sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            filter_employee_payments!(),
            " ORDER BY p.reference_month DESC, p.created_at DESC, p.id DESC LIMIT $8 OFFSET $9"
        ))
        .bind(company_id)
        .bind(filter.employee_id)
        .bind(kind)
        .bind(status)
        .bind(filter.from_month)
        .bind(filter.to_month)
        .bind(origin)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let (total, amount, waiting_employees): (i64, i64, Vec<Uuid>) = sqlx::query_as(concat!(
            "SELECT count(*), COALESCE(sum(p.amount) FILTER (WHERE p.status = 'registered'), 0)::bigint,
                    COALESCE(array_agg(DISTINCT p.employee_id) FILTER (
                      WHERE p.kind = 'advance' AND p.status = 'registered'
                        AND p.amount - COALESCE(p.deducted_amount, 0) > (
                              SELECT COALESCE(sum(s.amount) FILTER (WHERE s.salary_id <> s.advance_id), 0)
                              FROM finance.salary_advance_parts s
                              WHERE s.company_id = p.company_id AND s.advance_id = p.id
                              HAVING count(*) > 0)), '{}')
             FROM finance.employee_payments p",
            filter_employee_payments!()
        ))
        .bind(company_id)
        .bind(filter.employee_id)
        .bind(kind)
        .bind(status)
        .bind(filter.from_month)
        .bind(filter.to_month)
        .bind(origin)
        .fetch_one(&self.pool)
        .await?;
        Ok(EmployeePaymentPage {
            items: rows.into_iter().map(restore).collect::<Result<_, _>>()?,
            total,
            amount,
            waiting_employees,
        })
    }

    async fn find_scheduled_salary_payments(
        &self,
        company_id: Uuid,
        launch_ids: &[Uuid],
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            " WHERE p.company_id = $1 AND p.origin = 'scheduled_salary' AND p.origin_id = ANY($2)
              ORDER BY p.id"
        ))
        .bind(company_id)
        .bind(launch_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(restore)
        .collect()
    }

    async fn registered_salary_month(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        reference_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            " WHERE p.company_id = $1 AND p.employee_id = $2 AND p.reference_month = $3
                AND p.kind IN ('salary', 'advance') AND p.status = 'registered'
              ORDER BY p.id"
        ))
        .bind(company_id)
        .bind(employee_id)
        .bind(reference_month)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(restore)
        .collect()
    }

    async fn registered_salary_months_from(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        first_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            " WHERE p.company_id = $1 AND p.employee_id = $2 AND p.reference_month >= $3
                AND p.kind IN ('salary', 'advance') AND p.status = 'registered'
              ORDER BY p.reference_month, p.id"
        ))
        .bind(company_id)
        .bind(employee_id)
        .bind(first_month)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(restore)
        .collect()
    }

    async fn salary_history(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SalaryHistory, RepositoryError> {
        let registered = sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            " WHERE p.company_id = $1 AND p.employee_id = $2
                AND p.kind IN ('salary', 'advance') AND p.status = 'registered'
              ORDER BY p.id"
        ))
        .bind(company_id)
        .bind(employee_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(restore)
        .collect::<Result<_, _>>()?;
        let first_launched = sqlx::query_scalar(
            "SELECT min(reference_month) FROM finance.employee_payments
             WHERE company_id = $1 AND employee_id = $2 AND origin = 'scheduled_salary'",
        )
        .bind(company_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(SalaryHistory {
            registered,
            first_launched,
        })
    }

    async fn carry_payments(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            " WHERE p.company_id = $1
                AND p.employee_id IN (
                      SELECT a.employee_id FROM finance.employee_payments a
                      JOIN finance.salary_advance_parts g
                        ON g.company_id = a.company_id AND g.advance_id = a.id
                      WHERE a.company_id = $1 AND a.employee_id = ANY($2) AND a.kind = 'advance')
                AND (p.kind = 'salary' OR (p.kind = 'advance' AND EXISTS (
                      SELECT 1 FROM finance.salary_advance_parts g
                      WHERE g.company_id = p.company_id AND g.advance_id = p.id)))
              ORDER BY p.reference_month, p.created_at, p.id"
        ))
        .bind(company_id)
        .bind(employee_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(restore)
        .collect()
    }

    async fn repeating_salary_lines(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<RepeatingSalaryLines>, RepositoryError> {
        let row: Option<(i64, Json<Vec<RepeatingPeriodRow>>)> = sqlx::query_as(
            "SELECT version, periods FROM finance.repeating_salary_lines
             WHERE company_id = $1 AND employee_id = $2",
        )
        .bind(company_id)
        .bind(employee_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(version, periods)| {
            Ok(RepeatingSalaryLines::restore(
                company_id,
                employee_id,
                version,
                salary_lines::restore_periods(periods.0)?,
            ))
        })
        .transpose()
    }

    async fn undeducted_advances(
        &self,
        company_id: Uuid,
        salary_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT s.id, SUM(a.amount)::bigint
             FROM finance.employee_payments s
             JOIN finance.employee_payments a
               ON a.company_id = s.company_id AND a.employee_id = s.employee_id
              AND a.reference_month = s.reference_month
              AND a.kind = 'advance' AND a.status = 'registered'
             WHERE s.company_id = $1 AND s.id = ANY($2)
               AND s.origin = 'scheduled_salary' AND s.status = 'registered'
               AND NOT EXISTS (
                     SELECT 1 FROM finance.employee_payments d
                     WHERE d.company_id = a.company_id AND d.id = a.deducted_from
                       AND d.status = 'registered')
               AND NOT EXISTS (
                     SELECT 1 FROM finance.salary_advance_parts o
                     WHERE o.company_id = a.company_id AND o.advance_id = a.id)
             GROUP BY s.id",
        )
        .bind(company_id)
        .bind(salary_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn registered_between(
        &self,
        company_id: Uuid,
        from_month: NaiveDate,
        to_month: NaiveDate,
    ) -> Result<Vec<EmployeePayment>, RepositoryError> {
        sqlx::query_as::<_, EmployeePaymentRow>(concat!(
            select_employee_payments!(),
            " WHERE p.company_id = $1 AND p.status = 'registered'
                AND p.reference_month BETWEEN $2 AND $3
              ORDER BY p.reference_month, p.employee_id, p.id"
        ))
        .bind(company_id)
        .bind(from_month)
        .bind(to_month)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(restore)
        .collect()
    }
}
