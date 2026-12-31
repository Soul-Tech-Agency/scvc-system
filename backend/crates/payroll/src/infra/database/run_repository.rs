use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::open_month::ensure_open;
use crate::application::ports::closed_months::ClosedMonths;
#[cfg(test)]
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::repositories::traits::run_repository::{
    LastLine, MonthlyHistory, RunCounts, RunFilter, RunRepository, RunSummary,
};
use crate::enterprise::entities::allocation::Allocation;
use crate::enterprise::entities::run::{Bases, RubricLine, Run, RunEmployee, RunVersion, Totals};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

pub struct PgRunRepository {
    pool: PgPool,
    closed_months: Option<Arc<dyn ClosedMonths>>,
}

impl PgRunRepository {
    pub fn new(pool: PgPool, closed_months: Arc<dyn ClosedMonths>) -> Self {
        Self {
            pool,
            closed_months: Some(closed_months),
        }
    }

    /// For who only reads: it can't ask about the month, so its writes fail.
    pub fn read_only(pool: PgPool) -> Self {
        Self {
            pool,
            closed_months: None,
        }
    }

    #[cfg(test)]
    pub fn with_open_months(pool: PgPool) -> Self {
        Self::new(pool, Arc::new(FakeClosedMonths::default()))
    }

    async fn ensure_open(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        month: NaiveDate,
    ) -> Result<(), RepositoryError> {
        let closed_months = self.closed_months.as_deref().ok_or_else(|| {
            RepositoryError::Unexpected("a read-only run repository was asked to write".into())
        })?;
        ensure_open(conn, closed_months, company_id, month).await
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

#[derive(sqlx::FromRow)]
struct SummaryRow {
    #[sqlx(flatten)]
    run: RunRow,
    number: i32,
    void: bool,
    earnings: i64,
    deductions: i64,
    net: i64,
    reported_earnings: Option<i64>,
    reported_deductions: Option<i64>,
    reported_net: Option<i64>,
    employees: i64,
    total: i64,
}

fn reported_of(earnings: Option<i64>, deductions: Option<i64>, net: Option<i64>) -> Option<Totals> {
    match (earnings, deductions, net) {
        (Some(earnings), Some(deductions), Some(net)) => Some(Totals {
            earnings,
            deductions,
            net,
        }),
        _ => None,
    }
}

const FILTER: &str = "r.company_id = $1
  AND ($2::date IS NULL OR r.competence >= $2)
  AND ($3::date IS NULL OR r.competence <= $3)
  AND ($4::text IS NULL OR r.run_type = $4)";

const SELECT_VERSION: &str = "SELECT id, company_id, run_id, number, kind, source, import_id,
       reported_earnings, reported_deductions, reported_net, reason, created_by, created_at
FROM payroll.run_versions";

async fn load_versions(
    conn: &mut PgConnection,
    company_id: Uuid,
    rows: Vec<VersionRow>,
) -> Result<Vec<RunVersion>, RepositoryError> {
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

async fn insert_snapshots(
    conn: &mut PgConnection,
    snapshots: &[Allocation],
) -> Result<(), RepositoryError> {
    for snapshot in snapshots {
        let inserted: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO payroll.allocations
               (id, company_id, employee_id, scope, valid_from, origin, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (company_id, employee_id, scope, valid_from) WHERE superseded_at IS NULL
             DO NOTHING RETURNING id",
        )
        .bind(snapshot.id())
        .bind(snapshot.company_id())
        .bind(snapshot.employee_id())
        .bind(snapshot.scope().as_str())
        .bind(snapshot.valid_from().first_day())
        .bind(snapshot.origin().as_str())
        .bind(snapshot.created_by())
        .bind(snapshot.created_at())
        .fetch_optional(&mut *conn)
        .await?;
        if inserted.is_some() {
            super::allocation_repository::insert_shares(conn, snapshot).await?;
        }
    }
    Ok(())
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

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RunFilter,
        page: &PageRequest,
    ) -> Result<Page<RunSummary>, RepositoryError> {
        let rows: Vec<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "WITH page AS (
               SELECT r.id, r.company_id, r.competence, r.run_type, r.label, r.created_by, r.created_at,
                      v.id AS run_version_id, count(*) OVER () AS total
               FROM payroll.runs r
               JOIN payroll.current_run_versions v ON v.company_id = r.company_id AND v.run_id = r.id
               WHERE {FILTER}
               ORDER BY r.competence DESC, r.created_at DESC, r.id DESC
               LIMIT $5 OFFSET $6
             )
             SELECT r.id, r.company_id, r.competence, r.run_type, r.label, r.created_by, r.created_at,
                    t.number, t.kind = 'reversal' AS void, t.earnings, t.deductions, t.net, t.reported_earnings,
                    t.reported_deductions, t.reported_net,
                    (SELECT count(*) FROM payroll.run_employees e
                     WHERE e.company_id = r.company_id AND e.run_version_id = r.run_version_id) AS employees,
                    r.total
             FROM page r
             CROSS JOIN LATERAL (
               SELECT * FROM payroll.run_version_totals t
               WHERE t.company_id = r.company_id AND t.run_version_id = r.run_version_id
               OFFSET 0
             ) t
             ORDER BY r.competence DESC, r.created_at DESC, r.id DESC"
        )))
        .bind(company_id)
        .bind(filter.from.map(|competence| competence.first_day()))
        .bind(filter.to.map(|competence| competence.first_day()))
        .bind(filter.run_type.map(|run_type| run_type.as_str()))
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total = match rows.first() {
            Some(row) => row.total,
            None => self.counts(company_id, filter).await?.total,
        };
        let items = rows
            .into_iter()
            .map(|row| {
                Ok(RunSummary {
                    current_number: row.number,
                    void: row.void,
                    totals: Totals {
                        earnings: row.earnings,
                        deductions: row.deductions,
                        net: row.net,
                    },
                    reported: reported_of(
                        row.reported_earnings,
                        row.reported_deductions,
                        row.reported_net,
                    ),
                    employees: row.employees,
                    run: row.run.into_run().map_err(corrupt)?,
                })
            })
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        Ok(Page { items, total })
    }

    async fn counts(
        &self,
        company_id: Uuid,
        filter: &RunFilter,
    ) -> Result<RunCounts, RepositoryError> {
        let (total, void, differs): (i64, i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT count(*),
                    count(*) FILTER (WHERE t.void),
                    count(*) FILTER (WHERE NOT t.void AND NOT t.totals_match)
             FROM payroll.runs r
             JOIN payroll.run_totals t ON t.company_id = r.company_id AND t.run_id = r.id
             WHERE {FILTER}"
        )))
        .bind(company_id)
        .bind(filter.from.map(|competence| competence.first_day()))
        .bind(filter.to.map(|competence| competence.first_day()))
        .bind(filter.run_type.map(|run_type| run_type.as_str()))
        .fetch_one(&self.pool)
        .await?;
        Ok(RunCounts {
            total,
            void,
            differs,
        })
    }

    async fn monthly_history(&self, company_id: Uuid) -> Result<MonthlyHistory, RepositoryError> {
        let first: Option<NaiveDate> =
            sqlx::query_scalar("SELECT min(competence) FROM payroll.runs WHERE company_id = $1")
                .bind(company_id)
                .fetch_one(&self.pool)
                .await?;
        let recorded: Vec<NaiveDate> = sqlx::query_scalar(
            "SELECT DISTINCT r.competence
             FROM payroll.runs r
             JOIN payroll.current_run_versions v ON v.company_id = r.company_id AND v.run_id = r.id
             WHERE r.company_id = $1 AND r.run_type = 'monthly' AND v.kind <> 'reversal'",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        let competence = |date: NaiveDate| Competence::new("competence", date).map_err(corrupt);
        Ok(MonthlyHistory {
            first_run: first.map(competence).transpose()?,
            recorded_monthly: recorded
                .into_iter()
                .map(competence)
                .collect::<Result<BTreeSet<_>, _>>()?,
        })
    }

    async fn last_monthly_lines(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, LastLine>, RepositoryError> {
        let rows: Vec<(Uuid, String, i64, i32)> = sqlx::query_as(
            "SELECT DISTINCT ON (e.employee_id) e.employee_id, e.job_title, e.base_salary, e.monthly_hours
             FROM payroll.runs r
             JOIN payroll.current_run_versions v
               ON v.company_id = r.company_id AND v.run_id = r.id AND v.kind = 'recorded'
             JOIN payroll.run_employees e ON e.company_id = v.company_id AND e.run_version_id = v.id
             WHERE r.company_id = $1 AND r.run_type = 'monthly' AND e.employee_id = ANY($2)
             ORDER BY e.employee_id, r.competence DESC",
        )
        .bind(company_id)
        .bind(employee_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, job_title, base_salary, monthly_hours)| {
                (
                    id,
                    LastLine {
                        job_title,
                        base_salary,
                        monthly_hours,
                    },
                )
            })
            .collect())
    }

    async fn versions(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<RunVersion>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<VersionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_VERSION} WHERE company_id = $1 AND run_id = $2 ORDER BY number"
        )))
        .bind(company_id)
        .bind(run_id)
        .fetch_all(&mut *conn)
        .await?;
        load_versions(&mut conn, company_id, rows).await
    }

    async fn run_of_line(
        &self,
        company_id: Uuid,
        run_employee_id: Uuid,
    ) -> Result<Option<(Run, Vec<RunVersion>)>, RepositoryError> {
        let run_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT v.run_id FROM payroll.run_employees e
             JOIN payroll.run_versions v ON v.company_id = e.company_id AND v.id = e.run_version_id
             WHERE e.company_id = $1 AND e.id = $2",
        )
        .bind(company_id)
        .bind(run_employee_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(run_id) = run_id else {
            return Ok(None);
        };
        let Some(run) = self.find(company_id, run_id).await? else {
            return Ok(None);
        };
        Ok(Some((run, self.versions(company_id, run_id).await?)))
    }

    async fn history(
        &self,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Vec<(Run, Vec<RunVersion>)>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let runs: Vec<RunRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_RUN} WHERE company_id = $1 AND competence BETWEEN $2 AND $3 ORDER BY competence, id"
        )))
        .bind(company_id)
        .bind(from.first_day())
        .bind(to.first_day())
        .fetch_all(&mut *conn)
        .await?;
        let run_ids: Vec<Uuid> = runs.iter().map(|run| run.id).collect();
        let rows: Vec<VersionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_VERSION} WHERE company_id = $1 AND run_id = ANY($2) ORDER BY run_id, number"
        )))
        .bind(company_id)
        .bind(&run_ids)
        .fetch_all(&mut *conn)
        .await?;
        let versions = load_versions(&mut conn, company_id, rows).await?;
        let mut by_run: HashMap<Uuid, Vec<RunVersion>> = HashMap::new();
        for version in versions {
            by_run.entry(version.run_id()).or_default().push(version);
        }
        runs.into_iter()
            .map(|row| {
                let mut own = by_run.remove(&row.id).unwrap_or_default();
                own.sort_by_key(RunVersion::number);
                row.into_run().map(|run| (run, own)).map_err(corrupt)
            })
            .collect()
    }

    async fn month_versions(
        &self,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Vec<(Run, RunVersion)>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let runs: Vec<RunRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_RUN} WHERE company_id = $1 AND competence BETWEEN $2 AND $3 ORDER BY competence, id"
        )))
        .bind(company_id)
        .bind(from.first_day())
        .bind(to.first_day())
        .fetch_all(&mut *conn)
        .await?;
        let run_ids: Vec<Uuid> = runs.iter().map(|run| run.id).collect();
        let rows: Vec<VersionRow> = sqlx::query_as(
            "SELECT id, company_id, run_id, number, kind, source, import_id, reported_earnings,
                    reported_deductions, reported_net, reason, created_by, created_at
             FROM payroll.current_run_versions
             WHERE company_id = $1 AND run_id = ANY($2) AND kind = 'recorded'",
        )
        .bind(company_id)
        .bind(&run_ids)
        .fetch_all(&mut *conn)
        .await?;
        let versions = load_versions(&mut conn, company_id, rows).await?;
        let mut by_run: HashMap<Uuid, RunVersion> = versions
            .into_iter()
            .map(|version| (version.run_id(), version))
            .collect();
        runs.into_iter()
            .filter_map(|row| {
                let version = by_run.remove(&row.id)?;
                Some(row.into_run().map(|run| (run, version)).map_err(corrupt))
            })
            .collect()
    }

    async fn record(
        &self,
        run: &Run,
        version: &RunVersion,
        snapshots: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        self.ensure_open(&mut tx, run.company_id(), run.competence().first_day())
            .await?;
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
        insert_snapshots(&mut tx, snapshots).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn add_version(
        &self,
        version: &RunVersion,
        snapshots: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let month: NaiveDate = sqlx::query_scalar(
            "SELECT competence FROM payroll.runs WHERE company_id = $1 AND id = $2",
        )
        .bind(version.company_id())
        .bind(version.run_id())
        .fetch_one(&mut *tx)
        .await?;
        self.ensure_open(&mut tx, version.company_id(), month)
            .await?;
        insert_version(&mut tx, version).await?;
        insert_snapshots(&mut tx, snapshots).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
