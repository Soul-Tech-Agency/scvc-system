use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::enterprise::entities::run::{Bases, RubricLine, Run, RunEmployee, RunVersion, Totals};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

pub struct PgRunRepository {
    pool: PgPool,
}

impl PgRunRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct RunRow {
    id: Uuid,
    company_id: Uuid,
    competence: NaiveDate,
    run_type: String,
    label: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

impl RunRow {
    fn into_run(self) -> Result<Run, DomainError> {
        Ok(Run::restore(
            self.id,
            self.company_id,
            Competence::new("competence", self.competence)?,
            self.run_type.parse()?,
            self.label,
            self.created_by,
            self.created_at,
        ))
    }
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    id: Uuid,
    company_id: Uuid,
    run_id: Uuid,
    number: i32,
    kind: String,
    source: String,
    import_id: Option<Uuid>,
    reported_earnings: Option<i64>,
    reported_deductions: Option<i64>,
    reported_net: Option<i64>,
    reason: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct EmployeeRow {
    id: Uuid,
    run_version_id: Uuid,
    employee_id: Uuid,
    partner_id: Uuid,
    job_title: String,
    base_salary: i64,
    monthly_hours: i32,
    inss_base: i64,
    fgts_base: i64,
    fgts_amount: i64,
    irrf_base: i64,
}

#[derive(sqlx::FromRow)]
struct LineRow {
    id: Uuid,
    run_employee_id: Uuid,
    rubric_id: Uuid,
    nature: String,
    reference: Option<i64>,
    amount: i64,
    position: i16,
}

const SELECT_RUN: &str =
    "SELECT id, company_id, competence, run_type, label, created_by, created_at FROM payroll.runs";

async fn insert_version(
    conn: &mut PgConnection,
    version: &RunVersion,
) -> Result<(), RepositoryError> {
    let reported = version.reported();
    sqlx::query(
        "INSERT INTO payroll.run_versions
           (id, company_id, run_id, number, kind, source, import_id, reported_earnings,
            reported_deductions, reported_net, reason, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(version.id())
    .bind(version.company_id())
    .bind(version.run_id())
    .bind(version.number())
    .bind(version.kind().as_str())
    .bind(version.source().as_str())
    .bind(version.import_id())
    .bind(reported.map(|totals| totals.earnings))
    .bind(reported.map(|totals| totals.deductions))
    .bind(reported.map(|totals| totals.net))
    .bind(version.reason())
    .bind(version.created_by())
    .bind(version.created_at())
    .execute(&mut *conn)
    .await?;

    let employees = version.employees();
    if employees.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = employees.iter().map(RunEmployee::id).collect();
    let employee_ids: Vec<Uuid> = employees.iter().map(RunEmployee::employee_id).collect();
    let partner_ids: Vec<Uuid> = employees.iter().map(RunEmployee::partner_id).collect();
    let titles: Vec<&str> = employees.iter().map(RunEmployee::job_title).collect();
    let salaries: Vec<i64> = employees.iter().map(RunEmployee::base_salary).collect();
    let hours: Vec<i32> = employees.iter().map(RunEmployee::monthly_hours).collect();
    let inss: Vec<i64> = employees
        .iter()
        .map(|employee| employee.bases().inss_base)
        .collect();
    let fgts: Vec<i64> = employees
        .iter()
        .map(|employee| employee.bases().fgts_base)
        .collect();
    let fgts_amounts: Vec<i64> = employees
        .iter()
        .map(|employee| employee.bases().fgts_amount)
        .collect();
    let irrf: Vec<i64> = employees
        .iter()
        .map(|employee| employee.bases().irrf_base)
        .collect();
    sqlx::query(
        "INSERT INTO payroll.run_employees
           (id, company_id, run_version_id, employee_id, partner_id, job_title, base_salary,
            monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base)
         SELECT id, $1, $2, employee_id, partner_id, job_title, base_salary, monthly_hours,
                inss_base, fgts_base, fgts_amount, irrf_base
         FROM unnest($3::uuid[], $4::uuid[], $5::uuid[], $6::text[], $7::bigint[], $8::int[],
                     $9::bigint[], $10::bigint[], $11::bigint[], $12::bigint[])
           AS employees (id, employee_id, partner_id, job_title, base_salary, monthly_hours,
                         inss_base, fgts_base, fgts_amount, irrf_base)",
    )
    .bind(version.company_id())
    .bind(version.id())
    .bind(&ids)
    .bind(&employee_ids)
    .bind(&partner_ids)
    .bind(&titles)
    .bind(&salaries)
    .bind(&hours)
    .bind(&inss)
    .bind(&fgts)
    .bind(&fgts_amounts)
    .bind(&irrf)
    .execute(&mut *conn)
    .await?;

    let lines: Vec<(Uuid, &RubricLine)> = employees
        .iter()
        .flat_map(|employee| {
            employee
                .lines()
                .iter()
                .map(move |line| (employee.id(), line))
        })
        .collect();
    if lines.is_empty() {
        return Ok(());
    }
    let line_ids: Vec<Uuid> = lines.iter().map(|(_, line)| line.id()).collect();
    let owners: Vec<Uuid> = lines.iter().map(|(owner, _)| *owner).collect();
    let rubrics: Vec<Uuid> = lines.iter().map(|(_, line)| line.rubric_id()).collect();
    let natures: Vec<&str> = lines
        .iter()
        .map(|(_, line)| line.nature().as_str())
        .collect();
    let references: Vec<Option<i64>> = lines.iter().map(|(_, line)| line.reference()).collect();
    let amounts: Vec<i64> = lines.iter().map(|(_, line)| line.amount()).collect();
    let positions: Vec<i16> = lines.iter().map(|(_, line)| line.position()).collect();
    sqlx::query(
        "INSERT INTO payroll.run_rubric_lines
           (id, company_id, run_employee_id, rubric_id, nature, reference, amount, position)
         SELECT id, $1, run_employee_id, rubric_id, nature, reference, amount, position
         FROM unnest($2::uuid[], $3::uuid[], $4::uuid[], $5::text[], $6::bigint[], $7::bigint[],
                     $8::smallint[])
           AS lines (id, run_employee_id, rubric_id, nature, reference, amount, position)",
    )
    .bind(version.company_id())
    .bind(&line_ids)
    .bind(&owners)
    .bind(&rubrics)
    .bind(&natures)
    .bind(&references)
    .bind(&amounts)
    .bind(&positions)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn assemble(
    rows: Vec<VersionRow>,
    employees: Vec<EmployeeRow>,
    lines: Vec<LineRow>,
) -> Result<Vec<RunVersion>, DomainError> {
    let mut lines_by_employee: HashMap<Uuid, Vec<RubricLine>> = HashMap::new();
    for line in lines {
        lines_by_employee
            .entry(line.run_employee_id)
            .or_default()
            .push(RubricLine::restore(
                line.id,
                line.rubric_id,
                line.nature.parse()?,
                line.reference,
                line.amount,
                line.position,
            ));
    }
    let mut employees_by_version: HashMap<Uuid, Vec<RunEmployee>> = HashMap::new();
    for employee in employees {
        employees_by_version
            .entry(employee.run_version_id)
            .or_default()
            .push(RunEmployee::restore(
                employee.id,
                employee.employee_id,
                employee.partner_id,
                employee.job_title,
                employee.base_salary,
                employee.monthly_hours,
                Bases {
                    inss_base: employee.inss_base,
                    fgts_base: employee.fgts_base,
                    fgts_amount: employee.fgts_amount,
                    irrf_base: employee.irrf_base,
                },
                lines_by_employee.remove(&employee.id).unwrap_or_default(),
            ));
    }
    rows.into_iter()
        .map(|row| {
            let reported = match (
                row.reported_earnings,
                row.reported_deductions,
                row.reported_net,
            ) {
                (Some(earnings), Some(deductions), Some(net)) => Some(Totals {
                    earnings,
                    deductions,
                    net,
                }),
                _ => None,
            };
            Ok(RunVersion::restore(
                row.id,
                row.company_id,
                row.run_id,
                row.number,
                row.kind.parse()?,
                row.source.parse()?,
                row.import_id,
                reported,
                row.reason,
                employees_by_version.remove(&row.id).unwrap_or_default(),
                row.created_by,
                row.created_at,
            ))
        })
        .collect()
}

#[async_trait]
impl RunRepository for PgRunRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Run>, RepositoryError> {
        let row: Option<RunRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_RUN} WHERE company_id = $1 AND id = $2"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_run().map_err(corrupt)).transpose()
    }

    async fn find_by_key(
        &self,
        company_id: Uuid,
        competence: Competence,
        run_type: RunType,
        label: Option<&str>,
    ) -> Result<Option<Run>, RepositoryError> {
        let row: Option<RunRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_RUN} WHERE company_id = $1 AND competence = $2 AND run_type = $3
                            AND label IS NOT DISTINCT FROM $4"
        )))
        .bind(company_id)
        .bind(competence.first_day())
        .bind(run_type.as_str())
        .bind(label)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_run().map_err(corrupt)).transpose()
    }

    async fn versions(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<RunVersion>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<VersionRow> = sqlx::query_as(
            "SELECT id, company_id, run_id, number, kind, source, import_id, reported_earnings,
                    reported_deductions, reported_net, reason, created_by, created_at
             FROM payroll.run_versions WHERE company_id = $1 AND run_id = $2 ORDER BY number",
        )
        .bind(company_id)
        .bind(run_id)
        .fetch_all(&mut *conn)
        .await?;
        let version_ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let employees: Vec<EmployeeRow> = sqlx::query_as(
            "SELECT id, run_version_id, employee_id, partner_id, job_title, base_salary,
                    monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base
             FROM payroll.run_employees
             WHERE company_id = $1 AND run_version_id = ANY($2) ORDER BY run_version_id, id",
        )
        .bind(company_id)
        .bind(&version_ids)
        .fetch_all(&mut *conn)
        .await?;
        let employee_ids: Vec<Uuid> = employees.iter().map(|row| row.id).collect();
        let lines: Vec<LineRow> = sqlx::query_as(
            "SELECT id, run_employee_id, rubric_id, nature, reference, amount, position
             FROM payroll.run_rubric_lines
             WHERE company_id = $1 AND run_employee_id = ANY($2)",
        )
        .bind(company_id)
        .bind(&employee_ids)
        .fetch_all(&mut *conn)
        .await?;
        assemble(rows, employees, lines).map_err(corrupt)
    }

    async fn record(
        &self,
        run: &Run,
        version: &RunVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO payroll.runs (id, company_id, competence, run_type, label, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(run.id())
        .bind(run.company_id())
        .bind(run.competence().first_day())
        .bind(run.run_type().as_str())
        .bind(run.label())
        .bind(run.created_by())
        .bind(run.created_at())
        .execute(&mut *tx)
        .await?;
        insert_version(&mut tx, version).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn add_version(
        &self,
        version: &RunVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        insert_version(&mut tx, version).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
